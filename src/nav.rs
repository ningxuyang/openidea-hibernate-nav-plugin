//! Hibernate mapping resources and the project files they name.

use openidea_plugin::host::Project;
use openidea_plugin::text;
use openidea_plugin::Position;

const HIBERNATE_ROOT: &str = "hibernate-configuration";

/// The Hibernate mapping resource whose `resource` value contains `at`, if any.
///
/// Only `<mapping resource="…"/>` in a document whose root element is
/// `hibernate-configuration` counts; the value must be a relative classpath path.
pub fn resource_reference_at(text: &str, at: Position) -> Option<String> {
    let byte = text::offset(text, at)?;
    if root_local_name(text) != Some(HIBERNATE_ROOT) {
        return None;
    }
    // The enclosing tag: the nearest `<` before the position and `>` after it.
    let open = text[..byte].rfind('<')?;
    if text[open + 1..byte].contains('>') {
        return None;
    }
    let close = byte + text[byte..].find('>')?;
    if text[byte..close].contains('<') {
        return None;
    }
    let tag_name_end = open + 1 + text[open + 1..close].find(is_name_end).unwrap_or(close - open - 1);
    let tag_name = &text[open + 1..tag_name_end];
    if local_name(tag_name) != "mapping" {
        return None;
    }
    let mut i = tag_name_end;
    while i < close {
        while i < close && (text.as_bytes()[i].is_ascii_whitespace() || text.as_bytes()[i] == b'/') {
            i += 1;
        }
        if i >= close {
            break;
        }
        let name_start = i;
        while i < close && !is_name_end(text.as_bytes()[i] as char) && text.as_bytes()[i] != b'=' {
            i += 1;
        }
        let name = &text[name_start..i];
        if i == name_start {
            i += 1;
            continue;
        }
        while i < close && text.as_bytes()[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= close || text.as_bytes()[i] != b'=' {
            continue;
        }
        i += 1;
        while i < close && text.as_bytes()[i].is_ascii_whitespace() {
            i += 1;
        }
        let Some(&quote) = text.as_bytes().get(i) else { break };
        if quote != b'"' && quote != b'\'' {
            // An unquoted value is not a well-formed XML attribute: skip its token.
            while i < close && !text.as_bytes()[i].is_ascii_whitespace() {
                i += 1;
            }
            continue;
        }
        let value_start = i + 1;
        let value_end = value_start + text[value_start..close].bytes().position(|b| b == quote)?;
        if local_name(name) == "resource" && byte >= value_start && byte < value_end {
            let value = &text[value_start..value_end];
            return is_resource_path(value).then(|| value.to_owned());
        }
        i = value_end + 1;
    }
    None
}

/// The existing files `resource` names, the file's own resource root first.
///
/// A config inside `…/src/main/resources` or `…/src/test/resources` looks next to
/// itself first; otherwise the project's main then test resources are probed, then
/// every module's resource roots matching the path (without roots being detected).
pub fn resource_files(project: &Project, doc_path: &str, resource: &str) -> Vec<String> {
    let resource = resource.trim_start_matches('/');
    let path = doc_path.replace('\\', "/");
    if let Some(root) = enclosing_resource_root(&path) {
        let own = format!("{root}/{resource}");
        if project.exists(&own).unwrap_or(false) {
            return vec![own];
        }
    }
    let root = project.root().map(|r| r.replace('\\', "/")).unwrap_or_default();
    let root = root.trim_end_matches('/');
    let tiers = [
        format!("{root}/src/main/resources/{resource}"),
        format!("{root}/src/test/resources/{resource}"),
        format!("{root}/{resource}"),
    ];
    for candidate in tiers {
        if project.exists(&candidate).unwrap_or(false) {
            return vec![candidate];
        }
    }
    let mut hits = Vec::new();
    for glob in [format!("**/src/main/resources/{resource}"), format!("**/src/test/resources/{resource}")] {
        if let Ok(paths) = project.find_files(&glob, 32) {
            for file in paths {
                if !hits.contains(&file) {
                    hits.push(file);
                }
            }
        }
    }
    hits
}

fn is_name_end(c: char) -> bool {
    c.is_whitespace() || matches!(c, '/' | '>')
}

fn local_name(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

fn is_resource_path(value: &str) -> bool {
    let path = value.trim_start_matches('/');
    !path.is_empty()
        && !path.contains(':')
        && !path.contains('\\')
        && !path.chars().any(char::is_whitespace)
        && path.split('/').all(|seg| !seg.is_empty() && seg != "." && seg != "..")
}

/// The local name of the document's root element, skipping prolog markup.
fn root_local_name(text: &str) -> Option<&str> {
    let bytes = text.as_bytes();
    let mut i = usize::from(text.starts_with('\u{feff}')) * '\u{feff}'.len_utf8();
    while i < bytes.len() {
        i += text[i..].find('<')? + 1;
        if text[i..].starts_with("!--") {
            i += text[i..].find("-->")? + 3;
            continue;
        }
        if text[i..].starts_with('?') {
            i += text[i..].find("?>")? + 2;
            continue;
        }
        if text[i..].starts_with('!') {
            i = skip_declaration(text, i)?;
            continue;
        }
        if bytes.get(i) == Some(&b'/') {
            i += text[i..].find('>')? + 1;
            continue;
        }
        let start = i;
        while i < bytes.len() && !is_name_end(bytes[i] as char) {
            i += 1;
        }
        return Some(local_name(&text[start..i]));
    }
    None
}

/// The index after a `<!…>` declaration (DOCTYPE with quoted strings or an internal subset).
fn skip_declaration(text: &str, start: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut i = start + 1;
    let mut bracket = 0usize;
    let mut quote: Option<u8> = None;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == q {
                quote = None;
            }
        } else if b == b'"' || b == b'\'' {
            quote = Some(b);
        } else if b == b'[' {
            bracket += 1;
        } else if b == b']' {
            bracket = bracket.saturating_sub(1);
        } else if b == b'>' && bracket == 0 {
            return Some(i + 1);
        }
        i += 1;
    }
    None
}

/// The `…/src/main/resources` or `…/src/test/resources` root containing `path`.
fn enclosing_resource_root(path: &str) -> Option<&str> {
    for marker in ["/src/main/resources", "/src/test/resources"] {
        let mut from = 0;
        while let Some(rel) = path[from..].find(marker) {
            let at = from + rel;
            let end = at + marker.len();
            if path[end..].starts_with('/') {
                return Some(&path[..end]);
            }
            from = end;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use openidea_plugin::mock::MockHost;
    use openidea_plugin::providers::Document;

    fn config(resource: &str) -> String {
        [
            "<?xml version='1.0' encoding='utf-8'?>",
            "<!DOCTYPE hibernate-configuration PUBLIC \"-//Hibernate/Hibernate Configuration DTD 3.0//EN\" \"http://hibernate.sourceforge.net/hibernate-configuration-3.0.dtd\">",
            "<hibernate-configuration>",
            "  <session-factory>",
            &format!("    <mapping resource=\"{resource}\"/>"),
            "  </session-factory>",
            "</hibernate-configuration>",
        ]
        .join("\n")
    }

    fn at(text: &str, needle: &str) -> Position {
        text::position(text, text.find(needle).unwrap() + 1)
    }

    #[test]
    fn reads_the_mapping_resource_at_the_position() {
        let resource = "entity/systemv4/af-common-workflow/hbm/WorkFlow.hbm.xml";
        let doc = config(resource);
        assert_eq!(resource_reference_at(&doc, at(&doc, "hbm/WorkFlow")), Some(resource.into()));
        assert_eq!(resource_reference_at(&doc, at(&doc, "WorkFlow.hbm")), Some(resource.into()));
    }

    #[test]
    fn reads_a_single_quoted_value_across_lines() {
        let doc = "<hibernate-configuration>\n<mapping\n  resource='entity/a.hbm.xml'\n/>\n</hibernate-configuration>";
        assert_eq!(resource_reference_at(&doc, at(&doc, "a.hbm")), Some("entity/a.hbm.xml".into()));
    }

    #[test]
    fn declines_other_positions_documents_and_values() {
        let doc = config("entity/a.hbm.xml");
        assert_eq!(resource_reference_at(&doc, at(&doc, "mapping")), None);
        assert_eq!(resource_reference_at(&doc, at(&doc, "resource")), None);
        assert_eq!(resource_reference_at(&doc, at(&doc, "session-factory")), None);
        let mapping = "<hibernate-mapping>\n<mapping resource=\"entity/a.hbm.xml\"/>\n</hibernate-mapping>";
        assert_eq!(resource_reference_at(mapping, at(mapping, "a.hbm")), None);
        for bad in ["", "../a.hbm.xml", "classpath:a.hbm.xml", "C:/a.hbm.xml", "entity\\a.hbm.xml", "entity//a.hbm.xml"] {
            let doc = config(bad);
            let position = text::position(&doc, doc.find("resource=\"").unwrap() + 10);
            assert_eq!(resource_reference_at(&doc, position), None, "{bad}");
        }
    }

    #[test]
    fn project_files_prefer_the_configs_own_resource_root() {
        let host = MockHost::install();
        host.set_project_root(Some("/p"));
        let own = "/p/app/src/main/resources/entity/a.hbm.xml";
        let other = "/p/core/src/main/resources/entity/a.hbm.xml";
        host.add_file(own, "");
        host.add_file(other, "");
        let project = openidea_plugin::host::project_of("/p/app/src/main/resources/workflowSupport/hibernate.cfg.xml").unwrap();
        assert_eq!(
            resource_files(&project, "/p/app/src/main/resources/workflowSupport/hibernate.cfg.xml", "entity/a.hbm.xml"),
            [own]
        );
    }

    #[test]
    fn project_files_probe_the_project_root_and_then_other_modules() {
        let host = MockHost::install();
        host.set_project_root(Some("/p"));
        let module = "/p/core/src/main/resources/entity/a.hbm.xml";
        host.add_file(module, "");
        let project = openidea_plugin::host::project_of("/p/conf/hibernate.cfg.xml").unwrap();
        assert_eq!(resource_files(&project, "/p/conf/hibernate.cfg.xml", "entity/a.hbm.xml"), [module]);

        host.set_project_root(Some("/q"));
        let main = "/q/src/main/resources/entity/a.hbm.xml";
        host.add_file(main, "");
        let project = openidea_plugin::host::project_of("/q/conf/hibernate.cfg.xml").unwrap();
        assert_eq!(resource_files(&project, "/q/conf/hibernate.cfg.xml", "entity/a.hbm.xml"), [main]);
    }

    #[test]
    fn project_files_are_empty_when_missing_or_not_permitted() {
        let host = MockHost::install();
        host.set_project_root(Some("/p"));
        let project = openidea_plugin::host::project_of("/p/conf/hibernate.cfg.xml").unwrap();
        assert!(resource_files(&project, "/p/conf/hibernate.cfg.xml", "entity/missing.hbm.xml").is_empty());

        let host = MockHost::install().with_capabilities(&[]);
        host.set_project_root(Some("/p"));
        host.add_file("/p/conf/entity/a.hbm.xml", "");
        let project = openidea_plugin::host::project_of("/p/conf/hibernate.cfg.xml").unwrap();
        assert!(resource_files(&project, "/p/conf/hibernate.cfg.xml", "entity/a.hbm.xml").is_empty());
        drop(host);
    }

    #[test]
    fn definition_returns_the_mapping_file_location() {
        use openidea_plugin::providers::Providers;
        use openidea_plugin::{Location, Position, Range};
        use crate::HibernateNav;

        let host = MockHost::install();
        host.set_project_root(Some("/p"));
        let resource = "entity/systemv4/af-common-workflow/hbm/WorkFlow.hbm.xml";
        let file = "/p/src/main/resources/entity/systemv4/af-common-workflow/hbm/WorkFlow.hbm.xml";
        host.add_file(file, "");
        let text = config(resource);
        let doc = Document { path: "/p/src/main/resources/workflowSupport/hibernate.cfg.xml".into(), language: "xml".into(), version: 1, text: text.clone() };
        let found = HibernateNav.definition(&doc, at(&text, "hbm/WorkFlow"));
        assert_eq!(
            found,
            [Location { path: file.into(), range: Range::new(Position::new(0, 0), Position::new(0, 0)) }]
        );
        assert!(HibernateNav.definition(&doc, at(&text, "mapping")).is_empty());
        drop(host);
    }
}
