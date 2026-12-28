//! Generic resource navigation for XML configuration files in OpenIDEA.
//!
//! Ctrl+Click or Go to Declaration on any path-like XML attribute value that names
//! an existing project file opens that file: Logic/SQL registrations, Hibernate
//! mappings, includes and other configuration references.

mod nav;

use openidea_plugin::host;
use openidea_plugin::providers::{Document, Providers};
use openidea_plugin::{Error, Invocation, Location, Plugin, Position, Range, register_plugin};

#[derive(Default)]
pub struct HibernateNav;

impl Plugin for HibernateNav {
    fn run_command(&mut self, id: &str, _: &Invocation, _: Option<&str>) -> Result<Option<String>, Error> {
        Err(Error::NotFound(format!("command {id}")))
    }
}

impl Providers for HibernateNav {
    fn definition(&mut self, doc: &Document, at: Position) -> Vec<Location> {
        let Some(reference) = nav::resource_reference_at(&doc.text, at) else {
            return Vec::new();
        };
        let Some(project) = host::project_of(&doc.path) else {
            return Vec::new();
        };
        let start = Position::new(0, 0);
        nav::resource_files(&project, &doc.path, &reference)
            .into_iter()
            .map(|path| Location { path, range: Range::new(start, start) })
            .collect()
    }
}

register_plugin!(HibernateNav, providers);
