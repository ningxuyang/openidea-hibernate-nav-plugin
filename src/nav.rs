//! Resource references in XML configuration files and the project files they name.
//!
//! - Hibernate `<mapping resource="…"/>` in `hibernate-configuration`: a classpath resource.
//! - Logic `<logic path="…"/>` in a `<cfg>` file: relative to the sibling `logics/` folder.
//! - SQL `<sql path="…"/>` in a `<cfg>` file: relative to the sibling `sqls/` folder.

use openidea_plugin::host::Project;
use openidea_plugin::text;
use openidea_plugin::Position;

const HIBERNATE_ROOT: &str = "hibernate-configuration";
const CFG_ROOT: &str = "cfg";

/// Which kind of XML configuration entry a reference is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResourceKind {
    Hibernate,
    Logic,
    Sql,
}

impl ResourceKind {
    /// Folder next to `logic.xml` / `sql.xml` holding the registered files.
    fn subdir(self) -> Option<&'static str> {
        match self {
            Self::Hibernate => None,
            Self::Logic => Some("logics"),
            Self::Sql => Some("sqls"),
        }
    }
}

/// A resource path written in XML, with its value inside the quotes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourceRef {
    pub from: usize,
    pub to: usize,
    pub value: String,
    pub kind: ResourceKind,
}

/// The resource reference whose value contains `at`, if any:
/// `<mapping resource="…"/>` under `hibernate-configuration`,
/// or `<logic path="…"/>` / `<sql path="…"/>` under `cfg`.
pub fn resource_reference_at(text: &str, at: Position) -> Option<ResourceRef> {
    let byte = text::offset(text, at)?;
    if in_comment(text, byte) {
        return None;
    }
    let root = root_local_name(text)?;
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
    let tag_name = local_name(&text[open + 1..tag_name_end]);
    let (attribute, kind) = match (root, tag_name) {
        (HIBERNATE_ROOT, "mapping") => ("resource", ResourceKind::Hibernate),
        (CFG_ROOT, "logic") => ("path", ResourceKind::Logic),
        (CFG_ROOT, "sql") => ("path", ResourceKind::Sql),
        _ => return None,
    };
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
        if local_name(name) == attribute && byte >= value_start && byte < value_end {
            let value = &text[value_start..value_end];
            return is_reference_path(value).then(|| ResourceRef {
                from: value_start,
                to: value_end,
                value: value.to_owned(),
                kind,
            });
        }
        i = value_end + 1;
    }
    None
}

/// The existing files `reference` names, the most likely location first.
///
/// A Hibernate classpath resource is looked up in the config's own resource root
/// first, then the project's main and test resources, then every module's.
/// A Logic/SQL entry is looked up in the sibling `logics/` or `sqls/` folder
/// next to its XML file, then next to the XML file itself, the resource root,
/// and finally any module's `logics/` / `sqls/` folder.
pub fn resource_files(project: &Project, doc_path: &str, kind: ResourceKind, resource: &str) -> Vec<String> {
    let resource = resource.trim_start_matches('/');
    let path = doc_path.replace('\\', "/");
    let mut tiers: Vec<Vec<String>> = Vec::new();
    match kind {
        ResourceKind::Hibernate => {
            if let Some(root) = enclosing_resource_root(&path) {
                tiers.push(vec![format!("{root}/{resource}")]);
            }
            let root = project.root().map(|r| r.replace('\\', "/")).unwrap_or_default();
            let root = root.trim_end_matches('/');
            tiers.push(vec![format!("{root}/src/main/resources/{resource}")]);
            tiers.push(vec![format!("{root}/src/test/resources/{resource}")]);
            tiers.push(vec![format!("{root}/{resource}")]);
        }
        ResourceKind::Logic | ResourceKind::Sql => {
            let subdir = kind.subdir().unwrap_or("logics");
            if let Some((dir, _)) = path.rsplit_once('/') {
                tiers.push(vec![format!("{dir}/{subdir}/{resource}")]);
                tiers.push(vec![format!("{dir}/{resource}")]);
            }
            if let Some(root) = enclosing_resource_root(&path) {
                tiers.push(vec![format!("{root}/{subdir}/{resource}"), format!("{root}/{resource}")]);
            }
        }
    }
    for tier in &tiers {
        let found = existing(project, tier);
        if !found.is_empty() {
            return found;
        }
    }
    let globs = match kind {
        ResourceKind::Hibernate => [
            format!("**/src/main/resources/{resource}"),
            format!("**/src/test/resources/{resource}"),
        ],
        ResourceKind::Logic => [format!("**/logics/{resource}"), format!("**/{resource}")],
        ResourceKind::Sql => [format!("**/sqls/{resource}"), format!("**/{resource}")],
    };
    let mut hits = Vec::new();
    for glob in globs {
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

fn existing(project: &Project, candidates: &[String]) -> Vec<String> {
    let mut found = Vec::new();
    for candidate in candidates {
        if !found.contains(candidate) && project.exists(candidate).unwrap_or(false) {
            found.push(candidate.clone());
        }
    }
    found
}

fn is_name_end(c: char) -> bool {
    c.is_whitespace() || matches!(c, '/' | '>')
}

fn local_name(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

fn is_reference_path(value: &str) -> bool {
    let path = value.trim_start_matches('/');
    !path.is_empty()
        && !path.contains(':')
        && !path.contains('\\')
        && !path.chars().any(char::is_whitespace)
        && path.split('/').all(|seg| !seg.is_empty() && seg != "." && seg != "..")
}

/// Whether `byte` lies inside an XML comment.
fn in_comment(text: &str, byte: usize) -> bool {
    let before = &text[..byte];
    match (before.rfind("<!--"), before.rfind("-->")) {
        (Some(open), Some(close)) => open > close,
        (Some(_), None) => true,
        _ => false,
    }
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
    use openidea_plugin::{Location, Position, Range};

    fn hibernate(resource: &str) -> String {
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

    fn cfg(body: &str) -> String {
        format!("<cfg>\n{body}\n</cfg>")
    }

    fn at(text: &str, needle: &str) -> Position {
        text::position(text, text.find(needle).unwrap() + 1)
    }

    fn value_at(text: &str, needle: &str) -> Option<String> {
        resource_reference_at(text, at(text, needle)).map(|r| r.value)
    }

    #[test]
    fn reads_the_mapping_resource_at_the_position() {
        let resource = "entity/systemv4/af-common-workflow/hbm/WorkFlow.hbm.xml";
        let doc = hibernate(resource);
        let found = resource_reference_at(&doc, at(&doc, "hbm/WorkFlow")).unwrap();
        assert_eq!(found.kind, ResourceKind::Hibernate);
        assert_eq!(found.value, resource);
        assert_eq!(found.from, doc.find(resource).unwrap());
        assert_eq!(found.to, doc.find(resource).unwrap() + resource.len());
        assert_eq!(value_at(&doc, "WorkFlow.hbm"), Some(resource.into()));
    }

    #[test]
    fn reads_a_single_quoted_value_across_lines() {
        let doc = "<hibernate-configuration>\n<mapping\n  resource='entity/a.hbm.xml'\n/>\n</hibernate-configuration>";
        assert_eq!(value_at(doc, "a.hbm"), Some("entity/a.hbm.xml".into()));
    }

    #[test]
    fn declines_other_positions_documents_and_values() {
        let doc = hibernate("entity/a.hbm.xml");
        assert_eq!(resource_reference_at(&doc, at(&doc, "mapping")), None);
        assert_eq!(resource_reference_at(&doc, at(&doc, "resource")), None);
        assert_eq!(resource_reference_at(&doc, at(&doc, "session-factory")), None);
        let mapping = "<hibernate-mapping>\n<mapping resource=\"entity/a.hbm.xml\"/>\n</hibernate-mapping>";
        assert_eq!(resource_reference_at(mapping, at(mapping, "a.hbm")), None);
        for bad in ["", "../a.hbm.xml", "classpath:a.hbm.xml", "C:/a.hbm.xml", "entity\\a.hbm.xml", "entity//a.hbm.xml"] {
            let doc = hibernate(bad);
            let position = text::position(&doc, doc.find("resource=\"").unwrap() + 10);
            assert_eq!(resource_reference_at(&doc, position), None, "{bad}");
        }
    }

    #[test]
    fn reads_logic_and_sql_paths_in_cfg_files() {
        let doc = cfg(
            "<logic alias='save' path='defectBusiness/save.logic'/>\n<sql alias='list' path='defect/list.sql'/>",
        );
        let logic = resource_reference_at(&doc, at(&doc, "save.logic")).unwrap();
        assert_eq!(logic.kind, ResourceKind::Logic);
        assert_eq!(logic.value, "defectBusiness/save.logic");
        let sql = resource_reference_at(&doc, at(&doc, "list.sql")).unwrap();
        assert_eq!(sql.kind, ResourceKind::Sql);
        assert_eq!(sql.value, "defect/list.sql");
    }

    #[test]
    fn declines_commented_out_entries_and_other_attributes_or_roots() {
        let commented = cfg("<!-- <logic alias='old' path='old/old.logic'/> -->\n<logic alias='new' path='new.logic'/>");
        assert_eq!(resource_reference_at(&commented, at(&commented, "old.logic")), None);
        assert_eq!(value_at(&commented, "new.logic"), Some("new.logic".into()));

        let doc = cfg("<logic alias='a' path='a.logic'/><sql alias='b' path='b.sql'/><mapping resource='x.xml'/>");
        assert_eq!(resource_reference_at(&doc, at(&doc, "alias='a'")), None);
        assert_eq!(value_at(&doc, "a.logic"), Some("a.logic".into()));
        assert_eq!(value_at(&doc, "x.xml"), None, "mapping is only Hibernate's");
        assert_eq!(value_at(&doc, "b.sql"), Some("b.sql".into()));

        let wrong_root = "<project>\n<logic alias='a' path='a.logic'/>\n</project>";
        assert_eq!(resource_reference_at(wrong_root, at(wrong_root, "a.logic")), None);
        for bad in ["", "../a.logic", "classpath:a.logic", "C:/a.logic", "a\\b.logic", "a//b.logic"] {
            let doc = cfg(&format!("<logic alias='x' path='{bad}'/>"));
            let pos = text::position(&doc, doc.find("path='").unwrap() + 6);
            assert_eq!(resource_reference_at(&doc, pos), None, "{bad}");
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
            resource_files(&project, "/p/app/src/main/resources/workflowSupport/hibernate.cfg.xml", ResourceKind::Hibernate, "entity/a.hbm.xml"),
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
        assert_eq!(resource_files(&project, "/p/conf/hibernate.cfg.xml", ResourceKind::Hibernate, "entity/a.hbm.xml"), [module]);

        host.set_project_root(Some("/q"));
        let main = "/q/src/main/resources/entity/a.hbm.xml";
        host.add_file(main, "");
        let project = openidea_plugin::host::project_of("/q/conf/hibernate.cfg.xml").unwrap();
        assert_eq!(resource_files(&project, "/q/conf/hibernate.cfg.xml", ResourceKind::Hibernate, "entity/a.hbm.xml"), [main]);
    }

    #[test]
    fn logic_and_sql_paths_resolve_under_their_sibling_folders() {
        let host = MockHost::install();
        host.set_project_root(Some("/p"));
        let logic = "/p/app/src/main/resources/safecheck/logics/defectBusiness/a.logic";
        let sql = "/p/app/src/main/resources/safecheck/sqls/defect/a.sql";
        host.add_file(logic, "");
        host.add_file(sql, "");
        let doc = "/p/app/src/main/resources/safecheck/logic.xml";
        let project = openidea_plugin::host::project_of(doc).unwrap();
        assert_eq!(resource_files(&project, doc, ResourceKind::Logic, "defectBusiness/a.logic"), [logic]);
        let doc = "/p/app/src/main/resources/safecheck/sql.xml";
        let project = openidea_plugin::host::project_of(doc).unwrap();
        assert_eq!(resource_files(&project, doc, ResourceKind::Sql, "defect/a.sql"), [sql]);
    }

    #[test]
    fn logic_paths_fall_back_to_the_config_folder_then_other_modules() {
        let host = MockHost::install();
        host.set_project_root(Some("/p"));
        let near = "/p/conf/a.logic";
        host.add_file(near, "");
        let doc = "/p/conf/logic.xml";
        let project = openidea_plugin::host::project_of(doc).unwrap();
        assert_eq!(resource_files(&project, doc, ResourceKind::Logic, "a.logic"), [near]);

        let shaped = "/p/conf/b.logic";
        host.add_file(shaped, "");
        assert_eq!(resource_files(&project, doc, ResourceKind::Logic, "b.logic"), [shaped]);

        let far = "/p/core/logics/c.logic";
        host.add_file(far, "");
        assert_eq!(resource_files(&project, doc, ResourceKind::Logic, "c.logic"), [far]);
    }

    #[test]
    fn project_files_are_empty_when_missing_or_not_permitted() {
        let host = MockHost::install();
        host.set_project_root(Some("/p"));
        let project = openidea_plugin::host::project_of("/p/conf/hibernate.cfg.xml").unwrap();
        assert!(resource_files(&project, "/p/conf/hibernate.cfg.xml", ResourceKind::Hibernate, "entity/missing.hbm.xml").is_empty());

        let host = MockHost::install().with_capabilities(&[]);
        host.set_project_root(Some("/p"));
        host.add_file("/p/conf/entity/a.hbm.xml", "");
        let project = openidea_plugin::host::project_of("/p/conf/hibernate.cfg.xml").unwrap();
        assert!(resource_files(&project, "/p/conf/hibernate.cfg.xml", ResourceKind::Hibernate, "entity/a.hbm.xml").is_empty());
        drop(host);
    }

    #[test]
    fn definition_returns_the_mapping_file_location() {
        use openidea_plugin::providers::Providers;
        use crate::HibernateNav;

        let host = MockHost::install();
        host.set_project_root(Some("/p"));
        let resource = "entity/systemv4/af-common-workflow/hbm/WorkFlow.hbm.xml";
        let file = "/p/src/main/resources/entity/systemv4/af-common-workflow/hbm/WorkFlow.hbm.xml";
        host.add_file(file, "");
        let text = hibernate(resource);
        let doc = Document { path: "/p/src/main/resources/workflowSupport/hibernate.cfg.xml".into(), language: "xml".into(), version: 1, text: text.clone() };
        let mut nav = HibernateNav;
        let found = nav.definition(&doc, at(&text, "hbm/WorkFlow"));
        assert_eq!(
            found,
            [Location { path: file.into(), range: Range::new(Position::new(0, 0), Position::new(0, 0)) }]
        );
        assert!(nav.definition(&doc, at(&text, "mapping")).is_empty());
        drop(host);
    }

    #[test]
    fn definition_returns_logic_and_sql_file_locations() {
        use openidea_plugin::providers::Providers;
        use crate::HibernateNav;

        let host = MockHost::install();
        host.set_project_root(Some("/p"));
        let base = "/p/app/src/main/resources/safecheck";
        let logic = format!("{base}/logics/defectBusiness/a.logic");
        let sql = format!("{base}/sqls/defect/a.sql");
        host.add_file(&logic, "");
        host.add_file(&sql, "");
        let mut nav = HibernateNav;
        let text = cfg("<logic alias='a' path='defectBusiness/a.logic'/><sql alias='s' path='defect/a.sql'/>");
        let logic_doc = Document { path: format!("{base}/logic.xml"), language: "xml".into(), version: 1, text: text.clone() };
        let found = nav.definition(&logic_doc, at(&text, "a.logic"));
        assert_eq!(found, [Location { path: logic, range: Range::new(Position::new(0, 0), Position::new(0, 0)) }]);
        let sql_doc = Document { path: format!("{base}/sql.xml"), language: "xml".into(), version: 1, text: text.clone() };
        let found = nav.definition(&sql_doc, at(&text, "a.sql"));
        assert_eq!(found, [Location { path: sql, range: Range::new(Position::new(0, 0), Position::new(0, 0)) }]);
        drop(host);
    }
}
