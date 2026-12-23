# Hibernate Resource Navigation for OpenIDEA

An OpenIDEA plugin that makes Hibernate mapping resources navigable:

- Ctrl+Click / Go to Declaration on the value of `<mapping resource="…/WorkFlow.hbm.xml"/>`
  in `hibernate.cfg.xml` opens the matching `.hbm.xml` file.

## How it resolves the file

1. The resource root containing the config itself (`…/src/main/resources` or `…/src/test/resources`).
2. The project root's `src/main/resources`, then `src/test/resources`.
3. Any module's `**/src/main/resources` / `**/src/test/resources` (via `Project.find_files`).

When several modules match in step 3, OpenIDEA's chooser lists all of them.
Only `<mapping resource="…">` under a `hibernate-configuration` root is handled; JS/TS
imports and other references are left to the IDE's own navigation.

## Capabilities

- `project.read` — the plugin checks `Project.exists` / `Project.find_files` / `Project.root`
  to turn a resource path into an existing `.hbm.xml` file inside the open project. It does
  not read file contents, write files, run processes or use the network. Requires a trusted
  project (OpenIDEA refuses project file access otherwise).

## Build

Requires Rust with the `wasm32-wasip2` target. The SDK comes from the OpenIDEA v0.1.62 tag:

```sh
cargo test
cargo build --release --target wasm32-wasip2
mkdir -p dist && cp target/wasm32-wasip2/release/openidea_plugin_hibernate_nav.wasm dist/plugin.wasm
```

Pack and sign with the publisher key (keep the key file secret):

```sh
openidea-plugin pack . --key /path/to/ningxuyang.key --publisher ningxuyang
openidea-plugin check ningxuyang.hibernate-nav-0.1.0.oiplugin
```

## Install

- From the marketplace once listed (Settings › Plugins › Available), or
- Settings › Plugins › gear menu › **Install Plugin from Package File…** and pick
  `ningxuyang.hibernate-nav-0.1.0.oiplugin`, accepting the unsigned/signed prompt as
  shown, then grant `project.read`, or
- Link the folder while developing with `openidea-plugin link .`.

## License

Apache-2.0. See [LICENSE](LICENSE).

