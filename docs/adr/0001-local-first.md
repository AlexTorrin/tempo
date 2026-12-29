# 0001 · Accepted · Local modular monolith
One user needs offline chess analysis on Linux. Keep domain code in Rust behind ports and thin Tauri IPC. Store games and derived data in SQLite. Bind UI plugins at build time. This avoids a required server and keeps Android transport replaceable. Cost: local process supervision and explicit synchronization later.
