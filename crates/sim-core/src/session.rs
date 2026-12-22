//! A game in progress, as the player sees it between turns.
//!
//! The program design doc ("Interaction") has every change the player makes
//! go into a "pending this turn" queue that can be undone and redone, and be
//! submitted all at once when the turn ends. [`Session`] holds:
//!
//! * the committed [`World`] (the state at the start of the turn),
//! * the queue of pending [`Command`]s, each validated when it was queued,
//! * a preview world: the committed world with the queue applied, which
//!   every screen reads so the player sees the effect of their changes,
//! * the reports of every month played so far.
//!
//! Ending the turn passes the queue to
//! [`advance_month_with_ai`]. Because each command was validated
//! against the preview in queue order, and stage 1 applies them in the same
//! order to the same world, none of them is rejected.
//!
//! The session is pure: saving and loading it is done by `sim-save`.

use serde::Serialize;
use thiserror::Error;

use crate::command::{Applied, Charge, Command, CommandError, acting_airline, apply};
use crate::estimate::{ChangeEstimate, estimate_change};
use crate::game_data::GameData;
use crate::ids::{AirlineId, RouteId};
use crate::maintenance::schedule_unknown_checks;
use crate::relink::relink_cities;
use crate::report::TurnReport;
use crate::turn::{AiTurn, AirlineAi, TurnStage, advance_month_with_ai};
use crate::world::World;

/// Why the session refused a request.
#[derive(Debug, Clone, PartialEq, Eq, Error, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(tag = "kind", content = "detail", rename_all = "snake_case")]
pub enum SessionError {
    /// The command breaks a game rule.
    #[error("command rejected: {0}")]
    Command(CommandError),
    /// The command acts for another airline than the player's.
    #[error("the command does not act for the player's airline")]
    NotPlayerCommand,
    /// The player's airline is bankrupt; the game is over.
    #[error("the airline is bankrupt")]
    GameOver,
}

/// A queued command and what applying it to the preview did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct PendingCommand {
    /// The command.
    pub command: Command,
    /// Routes and aircraft it creates and costs it books.
    pub applied: Applied,
}

/// A game in progress: committed state, pending commands and history.
#[derive(Debug, Clone)]
pub struct Session {
    player: AirlineId,
    world: World,
    preview: World,
    pending: Vec<PendingCommand>,
    redo: Vec<Command>,
    reports: Vec<TurnReport>,
}

impl Session {
    /// Starts a session at the beginning of a turn with nothing queued.
    ///
    /// # Arguments
    /// * `world` - The committed world.
    /// * `player` - The player's airline.
    /// * `reports` - Reports of the months already played, oldest first.
    pub fn new(world: World, player: AirlineId, reports: Vec<TurnReport>) -> Session {
        Session {
            player,
            preview: world.clone(),
            world,
            pending: Vec::new(),
            redo: Vec::new(),
            reports,
        }
    }

    /// Restores a session with queued commands, for example from a save.
    ///
    /// City and market IDs are translated to the current base data first
    /// ([`relink_cities`]). Commands are queued again in order; one that no longer applies is
    /// dropped (the real turn would reject it anyway). Aircraft from saves
    /// written before C and D checks existed get their checks scheduled
    /// ([`schedule_unknown_checks`]), and worlds from before slots existed get
    /// the slots their schedule flies ([`crate::slots::grandfather`]).
    ///
    /// # Arguments
    /// * `city_codes` - Code of every city when the game was saved, indexed
    ///   by the city IDs in the save.
    ///
    /// # Returns
    /// The session and the number of commands that were dropped.
    pub fn restore(
        world: World,
        player: AirlineId,
        reports: Vec<TurnReport>,
        pending: &[Command],
        city_codes: &[String],
        data: &GameData,
    ) -> (Session, usize) {
        let mut world = world;
        let mut reports = reports;
        let pending = relink_cities(&mut world, &mut reports, pending, city_codes, data);
        schedule_unknown_checks(&mut world, &data.rules.maintenance);
        if !world.slots.enabled {
            // A save from before slots existed: the network keeps what it flies.
            crate::slots::grandfather(&mut world, data);
        }
        let mut session = Session::new(world, player, reports);
        let dropped = pending
            .iter()
            .filter(|c| session.submit(data, (*c).clone()).is_err())
            .count();
        (session, dropped)
    }

    /// The player's airline.
    pub fn player(&self) -> AirlineId {
        self.player
    }

    /// The committed world: the state at the start of the current turn.
    pub fn world(&self) -> &World {
        &self.world
    }

    /// The committed world with the pending commands applied.
    pub fn preview(&self) -> &World {
        &self.preview
    }

    /// The pending commands, in the order they will be applied.
    pub fn pending(&self) -> &[PendingCommand] {
        &self.pending
    }

    /// The pending commands without their effects, for saving.
    pub fn pending_commands(&self) -> Vec<Command> {
        self.pending.iter().map(|p| p.command.clone()).collect()
    }

    /// Whether [`Session::redo`] has something to restore.
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Reports of every month played, oldest first.
    pub fn reports(&self) -> &[TurnReport] {
        &self.reports
    }

    /// Costs the pending commands will book when the turn ends (route
    /// launches, lease return penalties). Capital payments are excluded: the
    /// preview's cash already reflects them. Unit: cents.
    pub fn pending_charges_cents(&self) -> i64 {
        self.pending
            .iter()
            .flat_map(|p| &p.applied.charges)
            .map(|c| match *c {
                Charge::RouteLaunch { cents, .. }
                | Charge::LeaseReturnPenalty { cents, .. }
                | Charge::AircraftModification { cents, .. }
                | Charge::AircraftStorage { cents, .. }
                | Charge::NamingRightsEnded { cents, .. } => cents,
                Charge::AircraftDeposit { .. }
                | Charge::AircraftSale { .. }
                | Charge::AirlineAcquisition { .. }
                | Charge::PropertyBuilt { .. }
                | Charge::PropertySale { .. } => 0,
            })
            .sum()
    }

    fn check_player(&self, command: &Command) -> Result<(), SessionError> {
        if self.preview.airline(self.player).is_none_or(|a| a.bankrupt) {
            return Err(SessionError::GameOver);
        }
        match acting_airline(&self.preview, command) {
            Some(a) if a == self.player => Ok(()),
            // An unknown route or aircraft: let the command report it.
            None => Ok(()),
            Some(_) => Err(SessionError::NotPlayerCommand),
        }
    }

    /// Queues a command after checking it against the preview.
    ///
    /// Clears the redo stack.
    ///
    /// # Errors
    /// [`SessionError`] if the command breaks a rule, acts for another
    /// airline, or the game is over. Nothing changes then.
    pub fn submit(&mut self, data: &GameData, command: Command) -> Result<&Applied, SessionError> {
        self.push(data, command)?;
        self.redo.clear();
        Ok(&self.pending[self.pending.len() - 1].applied)
    }

    fn push(&mut self, data: &GameData, command: Command) -> Result<(), SessionError> {
        self.check_player(&command)?;
        let applied = apply(&mut self.preview, data, &command).map_err(SessionError::Command)?;
        self.pending.push(PendingCommand { command, applied });
        Ok(())
    }

    /// Removes the last queued command and rebuilds the preview.
    ///
    /// # Returns
    /// Whether there was a command to remove.
    pub fn undo(&mut self, data: &GameData) -> bool {
        let Some(last) = self.pending.pop() else {
            return false;
        };
        self.redo.push(last.command);
        self.rebuild_preview(data);
        true
    }

    /// Queues again the command the last [`Session::undo`] removed.
    ///
    /// # Returns
    /// `Ok(false)` if there is nothing to redo.
    ///
    /// # Errors
    /// [`SessionError`] if the command no longer applies; it is then dropped.
    pub fn redo(&mut self, data: &GameData) -> Result<bool, SessionError> {
        let Some(command) = self.redo.pop() else {
            return Ok(false);
        };
        self.push(data, command)?;
        Ok(true)
    }

    /// Drops every pending command.
    pub fn clear_pending(&mut self) {
        self.pending.clear();
        self.redo.clear();
        self.preview = self.world.clone();
    }

    fn rebuild_preview(&mut self, data: &GameData) {
        let commands: Vec<Command> = self.pending.drain(..).map(|p| p.command).collect();
        self.preview = self.world.clone();
        for command in commands {
            // Each command applied in this order before, so it applies again.
            if let Ok(applied) = apply(&mut self.preview, data, &command) {
                self.pending.push(PendingCommand { command, applied });
            }
        }
    }

    /// Estimates what queuing `change` would do to next month's results.
    ///
    /// # Arguments
    /// * `route` - The route to focus on; `None` for the route `change` opens.
    ///
    /// # Errors
    /// [`SessionError`] if `change` would be refused by [`Session::submit`].
    pub fn estimate(
        &self,
        data: &GameData,
        change: &Command,
        route: Option<RouteId>,
    ) -> Result<ChangeEstimate, SessionError> {
        self.check_player(change)?;
        estimate_change(&self.world, data, self.player, &self.pending_commands(), change, route)
            .map_err(SessionError::Command)
    }

    /// Ends the turn: simulates the month with the pending commands and
    /// starts the next turn with an empty queue.
    ///
    /// # Arguments
    /// * `ai` - Decides the AI airlines' commands; they see last month's report.
    /// * `progress` - Told each pipeline stage before it runs.
    ///
    /// # Returns
    /// The month's report, also kept in [`Session::reports`].
    pub fn end_turn(
        &mut self,
        data: &GameData,
        ai: &dyn AirlineAi,
        progress: &mut dyn FnMut(TurnStage),
    ) -> &TurnReport {
        let commands = self.pending_commands();
        let turn = AiTurn {
            ai,
            last_report: self.reports.last(),
        };
        let report = advance_month_with_ai(&mut self.world, data, &commands, turn, progress);
        self.pending.clear();
        self.redo.clear();
        self.preview = self.world.clone();
        self.reports.push(report);
        &self.reports[self.reports.len() - 1]
    }
}
