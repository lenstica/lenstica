// Loaded before the script tests (bunfig.toml). FC_NUM_RUNS raises how many generated cases each
// property is checked against: the weekly deep run (deep-tests.yml) sets it high.
import fc from "fast-check";

const runs = Number(process.env.FC_NUM_RUNS);
if (runs > 0) fc.configureGlobal({ numRuns: runs });
