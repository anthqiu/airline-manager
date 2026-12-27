import type { AircraftCatalog } from '../../bindings/AircraftCatalog';
import type { AircraftTypeInfo } from '../../bindings/AircraftTypeInfo';
import type { AirlineId } from '../../bindings/AirlineId';
import type { CabinLayout } from '../../bindings/CabinLayout';
import type { Command } from '../../bindings/Command';
import type { DeliveryDates } from '../../bindings/DeliveryDates';
import type { FleetTerms } from '../../bindings/FleetTerms';
import type { Retrofits } from '../../bindings/Retrofits';
import type { UsedListingView } from '../../bindings/UsedListingView';

/** Ways to take an aircraft. */
export type Contract = 'buy' | 'lease';

/** What a contract means for the delivery. */
export type ContractDelivery = {
  /** Turns until it arrives; 0 for this month. */
  turns: number;
  /** Months of the delivery and the first checks. */
  dates: DeliveryDates;
};

/** An aircraft the player can order: a new one of a type, or one on the used market. */
export type AircraftOffer = {
  /** Its type. */
  type: AircraftTypeInfo;
  /** The aircraft on the used market; `null` for a new one. */
  listing: UsedListingView | null;
  /** Price without retrofits. Unit: cents. */
  priceCents: number;
  /** Rent. Unit: cents per month. */
  rentCentsPerMonth: number;
  /** Turns from delivery to the first C check. */
  cCheckInTurns: number;
  /** Turns from delivery to the first D check. */
  dCheckInTurns: number;
  /** Delivery under each contract. */
  delivery: Record<Contract, ContractDelivery>;
};

/** What the player chose on the order page. */
export type OrderChoices = {
  /** Buy or lease. */
  contract: Contract;
  /** Length of a lease. Unit: turns. */
  termTurns: number;
  /** Cabin layout. */
  cabin: CabinLayout;
  /** Retrofits. */
  retrofits: Retrofits;
};

/**
 * A new aircraft of a type.
 *
 * @param type - The type, which must be in production.
 * @param catalog - The catalogue the type is from.
 */
export function newOffer(type: AircraftTypeInfo, catalog: AircraftCatalog): AircraftOffer {
  const { terms, newDates } = catalog;
  const delivery = { turns: terms.newDeliveryTurns, dates: newDates };
  return {
    type,
    listing: null,
    priceCents: type.listPriceCents,
    rentCentsPerMonth: type.dryLeaseCentsPerMonth,
    cCheckInTurns: terms.cCheckIntervalTurns,
    dCheckInTurns: terms.dCheckIntervalTurns,
    delivery: { buy: delivery, lease: delivery },
  };
}

/**
 * An aircraft on the used market.
 *
 * @param listing - The aircraft.
 * @param type - Its type.
 * @param terms - Contract terms from the catalogue.
 */
export function usedOffer(
  listing: UsedListingView,
  type: AircraftTypeInfo,
  terms: FleetTerms,
): AircraftOffer {
  return {
    type,
    listing,
    priceCents: listing.priceCents,
    rentCentsPerMonth: listing.rentCentsPerMonth,
    cCheckInTurns: listing.cCheckInTurns,
    dCheckInTurns: listing.dCheckInTurns,
    delivery: {
      buy: { turns: terms.usedDeliveryTurns, dates: listing.bought },
      lease: { turns: terms.usedLeaseDeliveryTurns, dates: listing.leased },
    },
  };
}

/** The command that orders an aircraft. */
export function orderCommand(
  offer: AircraftOffer,
  airline: AirlineId,
  { contract, termTurns, cabin, retrofits }: OrderChoices,
): Command {
  if (offer.listing) {
    const order = { airline, listing: offer.listing.id, cabin, retrofits };
    return contract === 'buy'
      ? { type: 'buy_used_aircraft', ...order }
      : { type: 'lease_used_aircraft', ...order, term_turns: termTurns };
  }
  const order = { airline, aircraft_type: offer.type.id, age_years: 0, cabin, retrofits };
  return contract === 'buy'
    ? { type: 'buy_aircraft', ...order }
    : { type: 'lease_aircraft', ...order, term_turns: termTurns };
}
