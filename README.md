# Hibernate Resource Navigation for OpenIDEA

An OpenIDEA plugin that makes resource references in XML configuration files navigable.
Ctrl+Click / Go to Declaration on a resource path opens its file:

- **Hibernate**: `<mapping resource="…/WorkFlow.hbm.xml"/>` in `hibernate.cfg.xml`
- **Logic**: `<logic alias="…" path="…/save.logic"/>` in `logic.xml` (`<cfg>` root)
- **SQL**: `<sql alias="…" path="…/list.sql"/>` in `sql.xml` (`<cfg>` root)

## How it resolves the file

**Hibernate mapping resource**

1. The resource root containing the config itself (`…/src/main/resources` or `…/src/test/resources`).
2. The project root's `src/main/resources`, then `src/test/resources`.
3. Any module's `**/src/main/resources` / `**/src/test/resources` (via `Project.find_files`).

**Logic / SQL path in `<cfg>` XML**

1. The `logics/` or `sqls/` folder next to the XML file (`logic.xml` → `logics/`, `sql.xml` → `sqls/`).
2. The XML file's own folder (flat layout).
3. The enclosing resource root's `logics/` or `sqls/` folder, then the resource root itself.
4. Any module's `logics/` or `sqls/` folder (via `Project.find_files`).

When several modules match in the last step, OpenIDEA's chooser lists all of them.
Only `<mapping resource="…">` under `hibernate-configuration` and `<logic path="…">` /
`<sql path="…">` under `cfg` are handled; other XML, JS/TS imports and references are left
to the IDE's own navigation.

## Capabilities

- `project.read` — the plugin checks `Project.exists` / `Project.find_files` / `Project.root`
  to turn a resource path into an existing file inside the open project. It does not read
  file contents, write files, run processes or use the network. Requires a trusted project
  (OpenIDEA refuses project file access otherwise).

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
openidea-plugin check ningxuyang.hibernate-nav-0.2.0.oiplugin
```

## Install

- From the marketplace once listed (Settings › Plugins › Available), or
- Settings › Plugins › gear menu › **Install Plugin from Package File…** and pick
  `ningxuyang.hibernate-nav-0.2.0.oiplugin`, then grant `project.read`, or
- Link the folder while developing with `openidea-plugin link .`.

## License

Apache-2.0. See [LICENSE](LICENSE).
