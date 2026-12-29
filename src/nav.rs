//! Generic resource references in XML configuration files and the project files they name.
//!
//! Any quoted attribute value that looks like a project file path is resolved against
//! common configuration layouts: the sibling `logics/`, `sqls/`, `<tag>s/` folders, the
//! XML file's own folder, the resource root and project root, and finally any project file.

use openidea_plugin::host::Project;
use openidea_plugin::text;
use openidea_plugin::Position;

/// A path-like attribute value written in XML, with its value inside the quotes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourceRef {
    pub from: usize,
    pub to: usize,
    /// Element local name (`logic`, `sql`, `mapping`, `include`, …).
    pub tag: String,
    /// Attribute local name (`path`, `resource`, `file`, …).
    pub attribute: String,
    pub value: String,
}

/// The path-like XML attribute value containing `at`, if any.
///
/// Any element and any attribute counts: the caller decides by trying to resolve the
/// value to an existing project file, so new configuration kinds need no allow-list.
pub fn resource_reference_at(text: &str, at: Position) -> Option<ResourceRef> {
    let byte = text::offset(text, at)?;
    if in_comment(text, byte) {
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
    let raw = text[open + 1..close].trim_start();
    if raw.starts_with('/') || raw.starts_with('!') || raw.starts_with('?') {
        return None;
    }
    let tag_name_end = open + 1 + text[open + 1..close].trim_start().find(is_name_end).unwrap_or(close - open - 1);
    let tag = local_name(&text[open + 1..tag_name_end]).to_owned();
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
        if byte >= value_start && byte < value_end {
            let value = &text[value_start..value_end];
            return looks_like_reference(value).then(|| ResourceRef {
                from: value_start,
                to: value_end,
                tag: tag.clone(),
                attribute: local_name(name).to_owned(),
                value: value.to_owned(),
            });
        }
        i = value_end + 1;
    }
    None
}

/// The existing files `reference` names, the most likely location first.
///
/// Resolution order:
/// 1. next to the XML file: `<tag>s/<value>`, `<tag>/<value>`, then `<value>`;
/// 2. the enclosing resource root (`…/src/main|test/resources`): `<value>`,
///    `<tag>s/<value>`, `<tag>/<value>`;
/// 3. the project root and its `src/main|test/resources`;
/// 4. any project file matching `**/<tag>s/<value>` or `**/<value>`.
pub fn resource_files(project: &Project, doc_path: &str, reference: &ResourceRef) -> Vec<String> {
    let path = doc_path.replace('\\', "/");
    if looks_like_java_name(&reference.value) {
        let found = java_files(project, &path, reference.value.trim());
        if !found.is_empty() {
            return found;
        }
    }
    if !looks_like_path(&reference.value) {
        return Vec::new();
    }
    let value = normalized_value(&reference.value);
    let dir = path.rsplit_once('/').map(|(dir, _)| dir).unwrap_or("");
    let tag = reference.tag.trim();
    let mut sibling = Vec::new();
    if !tag.is_empty() {
        sibling.push(format!("{dir}/{tag}s/{value}"));
        sibling.push(format!("{dir}/{tag}/{value}"));
    }
    sibling.push(format!("{dir}/{value}"));

    let mut resource = Vec::new();
    if let Some(root) = enclosing_resource_root(&path) {
        resource.push(format!("{root}/{value}"));
        if !tag.is_empty() {
            resource.push(format!("{root}/{tag}s/{value}"));
            resource.push(format!("{root}/{tag}/{value}"));
        }
    }

    let mut project_level = Vec::new();
    if let Ok(root) = project.root() {
        let root = root.replace('\\', "/");
        let root = root.trim_end_matches('/');
        project_level.push(format!("{root}/{value}"));
        project_level.push(format!("{root}/src/main/resources/{value}"));
        project_level.push(format!("{root}/src/test/resources/{value}"));
    }

    for tier in [sibling, resource, project_level] {
        let found = existing(project, &tier);
        if !found.is_empty() {
            return found;
        }
    }

    let mut globs = Vec::new();
    if !tag.is_empty() {
        globs.push(format!("**/{tag}s/{value}"));
        globs.push(format!("**/{tag}/{value}"));
    }
    globs.push(format!("**/{value}"));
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

/// The existing Java source files `class_name` names, by convention and then by search.
///
/// A fully-qualified class name (`com.acme.Foo`, `com.acme.Outer$Inner`) is looked up
/// in the source root matching the XML config's module, the project's `src/main|test/java`,
/// then any module's standard source folders and finally any matching `.java` file.
fn java_files(project: &Project, doc_path: &str, class_name: &str) -> Vec<String> {
    let mut segments: Vec<&str> = class_name.split('.').collect();
    if segments.len() < 2 {
        return Vec::new();
    }
    let last = segments.len() - 1;
    let outer = segments[last].split('$').next().unwrap_or(segments[last]);
    segments[last] = outer;
    let rel = format!("{}.java", segments.join("/"));

    let mut tiers: Vec<Vec<String>> = Vec::new();
    if let Some(root) = enclosing_resource_root(doc_path) {
        let module = if let Some(base) = root.strip_suffix("/src/main/resources") {
            Some((base, "main"))
        } else {
            root.strip_suffix("/src/test/resources").map(|base| (base, "test"))
        };
        if let Some((base, kind)) = module {
            let prefix = if base.is_empty() { "" } else { base };
            tiers.push(vec![format!("{prefix}/src/{kind}/java/{rel}")]);
            let other = if kind == "main" { "test" } else { "main" };
            tiers.push(vec![format!("{prefix}/src/{other}/java/{rel}")]);
        }
    }
    if let Ok(root) = project.root() {
        let root = root.replace('\\', "/");
        let root = root.trim_end_matches('/');
        tiers.push(vec![format!("{root}/src/main/java/{rel}")]);
        tiers.push(vec![format!("{root}/src/test/java/{rel}")]);
    }
    for tier in &tiers {
        let found = existing(project, tier);
        if !found.is_empty() {
            return found;
        }
    }
    let mut hits = Vec::new();
    for glob in [format!("**/src/main/java/{rel}"), format!("**/src/test/java/{rel}"), format!("**/{rel}")] {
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

/// Whether `value` is a dotted Java class name (`com.acme.Foo`, `com.acme.Outer$Inner`).
fn looks_like_java_name(value: &str) -> bool {
    let value = value.trim();
    if value.len() > 260 || value.contains(['/', '\\', ':', '#']) {
        return false;
    }
    let mut segments = 0usize;
    for segment in value.split('.') {
        segments += 1;
        let mut chars = segment.chars();
        let Some(first) = chars.next() else { return false };
        if !(first.is_alphabetic() || first == '_' || first == '$') {
            return false;
        }
        if !chars.all(|c| c.is_alphanumeric() || c == '_' || c == '$') {
            return false;
        }
    }
    segments >= 2
}

/// `value` without `classpath:` prefixes, leading slashes, or `.` / `..` segments.
fn normalized_value(value: &str) -> String {
    let trimmed = value.trim();
    let trimmed = trimmed.strip_prefix("classpath*:").or_else(|| trimmed.strip_prefix("classpath:")).unwrap_or(trimmed);
    normalize(trimmed.trim_start_matches('/'))
}

fn existing(project: &Project, candidates: &[String]) -> Vec<String> {
    let mut found = Vec::new();
    for candidate in candidates {
        let candidate = normalize(candidate);
        if !found.contains(&candidate) && project.exists(&candidate).unwrap_or(false) {
            found.push(candidate);
        }
    }
    found
}

/// Removes empty, `.` and `..` segments from a `/`-separated path.
fn normalize(path: &str) -> String {
    let prefix = if path.starts_with('/') {
        "/"
    } else if path.len() >= 3 && path.as_bytes()[1] == b':' && path.as_bytes()[2] == b'/' {
        &path[..3]
    } else {
        ""
    };
    let mut parts: Vec<&str> = Vec::new();
    for segment in path[prefix.len()..].split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    format!("{prefix}{}", parts.join("/"))
}

fn is_name_end(c: char) -> bool {
    c.is_whitespace() || matches!(c, '/' | '>')
}

fn local_name(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

/// Whether `value` could name a project file or Java class rather than prose/URL/expression.
fn looks_like_reference(value: &str) -> bool {
    let value = value.trim();
    if value.is_empty() || value.len() > 260 {
        return false;
    }
    if value.starts_with('#')
        || value.contains('#')
        || value.starts_with("//")
        || value.starts_with("~/")
        || value.contains("://")
        || value.starts_with("data:")
        || value.starts_with("mailto:")
        || value.starts_with("javascript:")
        || ["{{", "${", "<%", "{%", "<?", "@{"].iter().any(|t| value.contains(t))
    {
        return false;
    }
    looks_like_path(value) || looks_like_java_name(value)
}

/// Whether `value` looks like a relative path or a file name with an extension.
fn looks_like_path(value: &str) -> bool {
    let path = value.strip_prefix("classpath*:").or_else(|| value.strip_prefix("classpath:")).unwrap_or(value);
    let path = path.trim_start_matches('/');
    if path.is_empty() || path.contains('\\') || path.contains(':') {
        return false;
    }
    if path.chars().any(|c| c.is_whitespace() || matches!(c, '{' | '}' | '<' | '>' | '*' | '?' | '|')) {
        return false;
    }
    // A relative path (`dir/file`) or a file name with an extension (`file.logic`).
    path.contains('/')
        || path.rsplit_once('.').is_some_and(|(stem, extension)| !stem.is_empty() && !extension.is_empty() && extension.len() <= 24)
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

/// Whether `byte` lies inside an XML comment.
fn in_comment(text: &str, byte: usize) -> bool {
    let before = &text[..byte];
    match (before.rfind("<!--"), before.rfind("-->")) {
        (Some(open), Some(close)) => open > close,
        (Some(_), None) => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openidea_plugin::mock::MockHost;
    use openidea_plugin::providers::Document;
    use openidea_plugin::{Location, Position, Range};

    fn at(text: &str, needle: &str) -> Position {
        text::position(text, text.find(needle).unwrap() + 1)
    }

    fn reference_at(text: &str, needle: &str) -> Option<ResourceRef> {
        resource_reference_at(text, at(text, needle))
    }

    fn ref_of(tag: &str, value: &str) -> ResourceRef {
        ResourceRef { from: 0, to: value.len(), tag: tag.into(), attribute: "path".into(), value: value.into() }
    }

    #[test]
    fn reads_any_path_like_attribute_value() {
        let doc = "<cfg>\n<logic alias='save' path='defectBusiness/save.logic'/>\n<sql alias='list' path='defect/list.sql'/>\n<include file='shared/head.xml'/>\n</cfg>";
        let logic = reference_at(doc, "save.logic").unwrap();
        assert_eq!((logic.tag.as_str(), logic.attribute.as_str(), logic.value.as_str()), ("logic", "path", "defectBusiness/save.logic"));
        let sql = reference_at(doc, "list.sql").unwrap();
        assert_eq!((sql.tag.as_str(), sql.value.as_str()), ("sql", "defect/list.sql"));
        let include = reference_at(doc, "head.xml").unwrap();
        assert_eq!((include.tag.as_str(), include.attribute.as_str(), include.value.as_str()), ("include", "file", "shared/head.xml"));
    }

    #[test]
    fn reads_single_quotes_across_lines_and_classpath_prefixes() {
        let doc = "<beans>\n<import\n  resource='classpath:shared/a.xml'\n/>\n</beans>";
        let found = reference_at(doc, "a.xml").unwrap();
        assert_eq!(found.value, "classpath:shared/a.xml");
    }

    #[test]
    fn declines_comments_non_path_values_and_positions_outside_values() {
        let commented = "<cfg><!-- <logic alias='old' path='old/old.logic'/> --><logic alias='new' path='new.logic'/></cfg>";
        assert_eq!(reference_at(commented, "old.logic"), None);
        assert_eq!(reference_at(commented, "new.logic").unwrap().value, "new.logic");
        assert_eq!(reference_at(commented, "alias='new'"), None);
        assert_eq!(reference_at(commented, "logic alias"), None);

        let non_paths = "<cfg a='hello world' b='https://x.org/a.xml' c='${path}' d='com.acme.Foo#bar'/>";
        for needle in ["hello", "https://", "${path}", "Foo#"] {
            assert_eq!(reference_at(non_paths, needle), None, "{needle}");
        }
        let text_value = "<cfg><x a='not-a-path' b='ok.xml'/></cfg>";
        assert!(reference_at(text_value, "ok.xml").is_some());
    }

    #[test]
    fn resolves_sibling_tag_folder_flat_folder_and_resource_root() {
        let host = MockHost::install();
        host.set_project_root(Some("/p"));
        let base = "/p/app/src/main/resources/safecheck";
        let logic = format!("{base}/logics/defectBusiness/a.logic");
        let sql = format!("{base}/sqls/defect/a.sql");
        let flat = format!("{base}/flat.xml");
        host.add_file(&logic, "");
        host.add_file(&sql, "");
        host.add_file(&flat, "");
        let project = openidea_plugin::host::project_of(&format!("{base}/logic.xml")).unwrap();
        assert_eq!(resource_files(&project, &format!("{base}/logic.xml"), &ref_of("logic", "defectBusiness/a.logic")), [logic]);
        assert_eq!(resource_files(&project, &format!("{base}/sql.xml"), &ref_of("sql", "defect/a.sql")), [sql]);
        assert_eq!(resource_files(&project, &format!("{base}/logic.xml"), &ref_of("logic", "flat.xml")), [flat]);

        let hbm = "/p/app/src/main/resources/entity/a.hbm.xml";
        host.add_file(hbm, "");
        let cfg = format!("{base}/workflowSupport/hibernate.cfg.xml");
        assert_eq!(resource_files(&project, &cfg, &ref_of("mapping", "entity/a.hbm.xml")), [hbm]);
        assert_eq!(resource_files(&project, &cfg, &ref_of("mapping", "classpath:entity/a.hbm.xml")), [hbm]);
    }

    #[test]
    fn resolves_generic_tags_and_other_layouts() {
        let host = MockHost::install();
        host.set_project_root(Some("/p"));
        let report = "/p/conf/reports/daily.rpt";
        let shared = "/p/conf/common/head.xml";
        let parent = "/p/shared/up.xml";
        let project_file = "/p/config/application.yml";
        let properties = "/p/conf/db.properties";
        host.add_file(report, "");
        host.add_file(shared, "");
        host.add_file(parent, "");
        host.add_file(project_file, "");
        host.add_file(properties, "");
        let doc = "/p/conf/main.xml";
        let project = openidea_plugin::host::project_of(doc).unwrap();
        assert_eq!(resource_files(&project, doc, &ref_of("report", "daily.rpt")), [report]);
        assert_eq!(resource_files(&project, doc, &ref_of("include", "common/head.xml")), [shared]);
        assert_eq!(resource_files(&project, doc, &ref_of("include", "../shared/up.xml")), [parent]);
        assert_eq!(resource_files(&project, doc, &ref_of("property", "config/application.yml")), [project_file]);
        assert_eq!(resource_files(&project, doc, &ref_of("property", "db.properties")), [properties]);
    }

    #[test]
    fn reads_and_resolves_java_class_names_in_plugins_xml() {
        let host = MockHost::install();
        host.set_project_root(Some("/p"));
        let base = "/p/app/src/main/resources";
        let doc = format!("{base}/plugins.xml");
        let java = "/p/app/src/main/java/com/af/v4/safecheck/utils/SafecheckUtils.java";
        let long = "/p/app/src/main/java/com/af/v4/safecheck/utils/VerificationCodeParamMD5.java";
        host.add_file(java, "");
        host.add_file(long, "");
        let text = "<cfg>\n<plugin alias='safecheckUtils' class='com.af.v4.safecheck.utils.SafecheckUtils'/>\n<plugin alias='md5' class='com.af.v4.safecheck.utils.VerificationCodeParamMD5'/>\n</cfg>";
        let short = reference_at(text, "SafecheckUtils").unwrap();
        assert_eq!((short.tag.as_str(), short.attribute.as_str()), ("plugin", "class"));
        assert_eq!(short.value, "com.af.v4.safecheck.utils.SafecheckUtils");
        let project = openidea_plugin::host::project_of(&doc).unwrap();
        assert_eq!(resource_files(&project, &doc, &short), [java]);
        let long_ref = reference_at(text, "VerificationCodeParamMD5").unwrap();
        assert_eq!(resource_files(&project, &doc, &long_ref), [long]);
    }

    #[test]
    fn java_classes_resolve_inner_classes_project_root_and_other_modules() {
        let host = MockHost::install();
        host.set_project_root(Some("/p"));
        let doc = "/p/app/src/main/resources/plugins.xml";
        let outer = "/p/app/src/main/java/com/acme/Outer.java";
        host.add_file(outer, "");
        let project = openidea_plugin::host::project_of(doc).unwrap();
        assert_eq!(resource_files(&project, doc, &ref_of("plugin", "com.acme.Outer$Inner")), [outer]);

        let root_doc = "/p/src/main/resources/plugins.xml";
        let foo = "/p/src/main/java/com/acme/Foo.java";
        host.add_file(foo, "");
        let project = openidea_plugin::host::project_of(root_doc).unwrap();
        assert_eq!(resource_files(&project, root_doc, &ref_of("plugin", "com.acme.Foo")), [foo]);

        let far = "/p/core/src/main/java/com/af/Bar.java";
        host.add_file(far, "");
        let conf_doc = "/p/conf/plugins.xml";
        let project = openidea_plugin::host::project_of(conf_doc).unwrap();
        assert_eq!(resource_files(&project, conf_doc, &ref_of("plugin", "com.af.Bar")), [far]);
    }

    #[test]
    fn falls_back_to_any_module_file() {
        let host = MockHost::install();
        host.set_project_root(Some("/p"));
        let far = "/p/core/logics/core/a.logic";
        let shared = "/p/core/resources/shared/config.xml";
        host.add_file(far, "");
        host.add_file(shared, "");
        let doc = "/p/conf/logic.xml";
        let project = openidea_plugin::host::project_of(doc).unwrap();
        assert_eq!(resource_files(&project, doc, &ref_of("logic", "core/a.logic")), [far]);
        assert_eq!(resource_files(&project, doc, &ref_of("include", "shared/config.xml")), [shared]);
    }

    #[test]
    fn project_files_are_empty_when_missing_or_not_permitted() {
        let host = MockHost::install();
        host.set_project_root(Some("/p"));
        let doc = "/p/conf/hibernate.cfg.xml";
        let project = openidea_plugin::host::project_of(doc).unwrap();
        assert!(resource_files(&project, doc, &ref_of("mapping", "entity/missing.hbm.xml")).is_empty());

        let host = MockHost::install().with_capabilities(&[]);
        host.set_project_root(Some("/p"));
        host.add_file("/p/conf/entity/a.hbm.xml", "");
        let project = openidea_plugin::host::project_of(doc).unwrap();
        assert!(resource_files(&project, doc, &ref_of("mapping", "entity/a.hbm.xml")).is_empty());
        drop(host);
    }

    #[test]
    fn definition_returns_locations_for_hibernate_logic_sql_and_generic_references() {
        use openidea_plugin::providers::Providers;
        use crate::HibernateNav;

        let host = MockHost::install();
        host.set_project_root(Some("/p"));
        let base = "/p/app/src/main/resources/safecheck";
        let hbm = "/p/app/src/main/resources/entity/a.hbm.xml";
        let logic = format!("{base}/logics/defectBusiness/a.logic");
        let sql = format!("{base}/sqls/defect/a.sql");
        let include = "/p/app/src/main/resources/shared/inc.xml";
        host.add_file(hbm, "");
        host.add_file(&logic, "");
        host.add_file(&sql, "");
        host.add_file(include, "");
        let text = format!(
            "<cfg><mapping resource='entity/a.hbm.xml'/><logic alias='a' path='defectBusiness/a.logic'/><sql alias='s' path='defect/a.sql'/><include file='../shared/inc.xml'/></cfg>"
        );
        let mut nav = HibernateNav;
        let mut doc_at = |needle: &str| {
            let doc = Document { path: format!("{base}/logic.xml"), language: "xml".into(), version: 1, text: text.clone() };
            nav.definition(&doc, at(&text, needle))
        };
        let target = |path: &str| Location { path: path.into(), range: Range::new(Position::new(0, 0), Position::new(0, 0)) };
        assert_eq!(doc_at("a.hbm.xml"), [target(hbm)]);
        assert_eq!(doc_at("alias"), Vec::<Location>::new());
        assert_eq!(doc_at("defectBusiness/a.logic"), [target(&logic)]);
        assert_eq!(doc_at("a.sql"), [target(&sql)]);
        assert_eq!(doc_at("inc.xml"), [target(include)]);
        drop(host);
    }
}
