# Simulation libraries

The simulation crates (`digitalrust-simulation`, `digitalrust-simulation-krabmaga`, `digitalrust-simulation-fabric`, `digitalrust-simulation-hybrid`, `digitalrust-simulation-c2sim`) and their documentation moved to [DafrionTech/dafrion-sim](https://github.com/DafrionTech/dafrion-sim) on 2026-12-18 ([ADR-032](../adr/ADR-032-simulation-foundation.md)), with their history. Their documentation is in that repository's [`docs/simulation`](https://github.com/DafrionTech/dafrion-sim/tree/main/docs/simulation). The last DigitalRust revision that contains them is 06826d0.

GroundSim and the SimManager app are in [FreeTAKTeam/r3akt-simmanager](https://github.com/FreeTAKTeam/r3akt-simmanager) ([ADR-031](../adr/ADR-031-simmanager-repository.md)), which pins dafrion-sim for the simulation crates and this repository for the Dionysus UI crates.
