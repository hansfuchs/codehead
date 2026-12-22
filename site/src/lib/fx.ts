/** Starts the site's dither effects and registers its custom elements. */
import { initDitherSpotlights } from './dither-spotlight.ts';
import { defineDitherGlow } from './dither-glow.ts';
import { ditherLife } from './dither-life.ts';
import { defineAsciiMonolith } from './monolith.ts';
import { defineCrew } from './crew.ts';
import { defineMachines } from './machines.ts';
import { defineWays } from './ways.ts';

defineDitherGlow();
defineAsciiMonolith();
defineCrew();
defineMachines();
defineWays();
initDitherSpotlights();
document.querySelectorAll<HTMLElement>('[data-life]').forEach(ditherLife);
