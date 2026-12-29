# XML Resource Navigation for OpenIDEA

An OpenIDEA plugin that makes resource references in XML configuration files navigable.
Ctrl+Click / Go to Declaration on **any path-like attribute value that names an existing
project file** opens that file.

Examples that work without any per-tag configuration:

- Logic: `<logic alias="save" path="defectBusiness/save.logic"/>` in `logic.xml` → sibling `logics/` folder
- SQL: `<sql alias="list" path="defect/list.sql"/>` in `sql.xml` → sibling `sqls/` folder
- Hibernate: `<mapping resource="entity/.../WorkFlow.hbm.xml"/>` → project resource root
- Java class names: `<plugin alias="safecheckUtils" class="com.af.v4.safecheck.utils.SafecheckUtils"/>` in `plugins.xml` → matching `.java` source file (supports `Outer$Inner` → `Outer.java`)
- Includes / other config: `<include file="common/head.xml"/>`, `<bean ... value="db.properties"/>`, `<import resource="classpath:shared/a.xml"/>`, …

## How it resolves the file

For a path-like attribute value `<value>` in an XML element `<tag>`:

1. next to the XML file: `<dir>/<tag>s/<value>`, `<dir>/<tag>/<value>`, then `<dir>/<value>`;
2. the enclosing resource root (`…/src/main/resources` or `…/src/test/resources`):
   `<root>/<value>`, `<root>/<tag>s/<value>`, `<root>/<tag>/<value>`;
3. the project root and its `src/main/resources` / `src/test/resources`;
4. any project file via `Project.find_files` (`**/<tag>s/<value>`, `**/<tag>/<value>`, `**/<value>`).

`classpath:` / `classpath*:` prefixes, leading `/`, and `.`/`..` segments are handled.

Java class names (`com.acme.Foo`, `com.acme.Outer$Inner`) resolve to `com/acme/Foo.java`
first in the source root matching the XML config's module (`src/main/resources` →
`src/main/java`, `src/test/resources` → `src/test/java`), then the project root's source
roots, then any module's `src/main/java` / `src/test/java` or matching `.java` file.

When several candidates match, OpenIDEA's chooser lists all of them.
Comments and non-path text/URL/template values are ignored; JS/TS imports and references
are left to the IDE's own navigation.

## Capabilities

- `project.read` — the plugin checks `Project.exists` / `Project.find_files` / `Project.root`
  to turn a value into an existing file inside the open project. It does not read file
  contents, write files, run processes or use the network. Requires a trusted project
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
openidea-plugin check ningxuyang.hibernate-nav-0.3.0.oiplugin
```

## Install

- From the marketplace once listed (Settings › Plugins › Available), or
- Settings › Plugins › gear menu › **Install Plugin from Package File…** and pick
  `ningxuyang.hibernate-nav-0.3.0.oiplugin`, then grant `project.read`, or
- Link the folder while developing with `openidea-plugin link .`.

## License

Apache-2.0. See [LICENSE](LICENSE).
