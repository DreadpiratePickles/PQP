# Blocked: needs a human (M3 Stage D, branch `m3/build`)

The coordinator adjudicated the five cases raised first, and the oracle erratum (`ORACLE_m3` = `104681b`) corrects them. With it, 70 of 71 M3 units pass, F0 passes 47 of 47 and M4a 37 of 37. One frozen unit still fails, and its failure follows from the erratum's own change to the script. It is not edited and not worked around.

Command: `make conformance MILESTONE=m3` (the `--test m3` target of `conformance/Cargo.toml`).

## `m3-power-loss-at-every-mutation`: a reboot of Y reports b to X

First error line: `tests/m3/property.rs:800:9: power loss Some((0, 0, false)): X never reaches its cap`

The fault-free run passes. It fails at the first fault, on party 0 (Y, the I side) at mutation 0 of the script, not torn.

Sequence (traced through the seals; `rules` bits are the `ResyncRule` set):
1. Setup. X (R) boots at 237, and its boot RESYNC(237) reaches Y. Y's b becomes 237, and G10 rule (c) seals Y's RESYNC(1), reporting 237. Since the erratum, that reply is noted and not delivered to X.
2. Step 1. X's `load` seals the boot RESYNC(238), and it reaches Y. Y loses power at its first mutation, the receipt commit.
3. Y reboots. `announced = 1`, so rule (a) is due (line 602, G8), and `load` seals RESYNC(2) with `rules = Boot`, reporting Y's b = 237. It reaches X.
4. X accepts it, and line 605 raises A to 237. X's cap is now block 477, and the script's 200 offers (`n < 200`) never reach it.

The same happens for every power loss of Y before X is capped. Each one makes rule (a) report b >= 237 to X. The script assumes that Y reports nothing before X is capped. Since the erratum, that holds only when Y never reboots. The unit itself injects those reboots.

The implementation follows line 602 (rule (a) at every boot), G8 and line 605. So does the reference model: `World::reboot` sets `boot_due` when `announced > 0`.

## What a human needs to decide

The setup needs to keep Y's later reports from releasing X, while every mutation stays covered. Some options:
- give Y a b that already equals X's eventual A, so Y's reports carry no news;
- drop the frames `load` releases on Y's side in step 1 and 2 (as the setup already drops Y's reply);
- arm faults on Y only from step 3 on, and cover Y's earlier mutations in a separate run that does not assert the cap.
