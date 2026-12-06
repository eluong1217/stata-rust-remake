# xtask

Developer tasks for the opendo workspace.

- `cargo xtask check-layers` fails if a crate depends on a crate in a higher layer. Order, lowest first: dta, data, lang, eval, commands, estimate, output, apps (cli and gui share the top layer).
