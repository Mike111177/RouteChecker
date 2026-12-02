import { labelOf, weeklySeconds } from "./format";
import type { Destination, Times } from "./types";

export interface Score {
  /** Places with a frequency set */
  visited: number;
  /** Of those, the ones with a known route */
  counted: number;
  seconds: number;
  /**
   * The same total without traffic. Places whose time has no traffic count
   * the same in both, so the difference is what traffic adds.
   */
  noTrafficSeconds: number;
  /** How many counted places have a time with traffic */
  withTraffic: number;
  /** Times still loading */
  waiting: number;
  unreachable: string[];
}

/** The impact score: weekly travel time to every place with a frequency set. */
export function weeklyScore(destinations: Destination[], times: Times): Score {
  const score: Score = {
    visited: 0,
    counted: 0,
    seconds: 0,
    noTrafficSeconds: 0,
    withTraffic: 0,
    waiting: 0,
    unreachable: [],
  };
  for (const destination of destinations) {
    if (!destination.visits?.count) continue;
    score.visited++;
    const commute = times[destination.id];
    if (commute) {
      score.seconds += weeklySeconds(commute.durationS, destination.visits);
      score.noTrafficSeconds += weeklySeconds(
        commute.noTrafficS ?? commute.durationS,
        destination.visits,
      );
      if (commute.noTrafficS !== undefined) score.withTraffic++;
      score.counted++;
    } else if (commute === null) score.unreachable.push(labelOf(destination));
    else score.waiting++;
  }
  return score;
}

/** The score is complete and usable for ranking. */
export const isReady = (s: Score) => s.counted > 0 && s.waiting === 0;
