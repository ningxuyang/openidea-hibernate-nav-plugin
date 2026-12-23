//! Hibernate mapping resource navigation for OpenIDEA.
//!
//! Ctrl+Click or Go to Declaration on a `<mapping resource="…"/>` value in
//! `hibernate.cfg.xml` opens the `.hbm.xml` file under the project's resource roots.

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
        let Some(resource) = nav::resource_reference_at(&doc.text, at) else {
            return Vec::new();
        };
        let Some(project) = host::project_of(&doc.path) else {
            return Vec::new();
        };
        let start = Position::new(0, 0);
        nav::resource_files(&project, &doc.path, &resource)
            .into_iter()
            .map(|path| Location { path, range: Range::new(start, start) })
            .collect()
    }
}

register_plugin!(HibernateNav, providers);
