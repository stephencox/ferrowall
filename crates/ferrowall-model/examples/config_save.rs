//! Saves config.xml through `Config::save()`, to check on an OPNsense VM that a save is
//! filed, logged and picked up by configd exactly like the PHP GUI's. With `--model`, the
//! model is loaded and written back unchanged first, which must change nothing but its
//! `persisted_at`.
//!
//!     config_save [--model 'OPNsense\Cron\Cron'] [config.xml]

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use ferrowall_model::fields::SystemFiles;
use ferrowall_model::{
    Backend, Config, Context, Error, InstalledModels, Model, ModelDefinition, Revision,
};

const MODELS: &str = "/usr/local/opnsense/mvc/app/models";

/// configd through `configctl`, which OPNsense ships.
#[derive(Debug)]
struct Configctl;

impl Backend for Configctl {
    fn configd_run(&self, action: &str) -> Result<String, Error> {
        let output = Command::new("/usr/local/sbin/configctl")
            .arg("--")
            .args(action.split(' '))
            .output()?;
        if !output.status.success() {
            return Err(Error::Model(format!("configctl {action} failed")));
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }
}

fn save(path: &Path, model: Option<&str>) -> Result<PathBuf, Error> {
    let mut config = Config::open(path)?;
    if let Some(class) = model {
        let definition = ModelDefinition::load(Path::new(MODELS), class)?;
        let system = SystemFiles::installed();
        let models = InstalledModels::new(MODELS);
        let document = config.document.clone();
        let ctx = Context {
            document: &document,
            system: &system,
            backend: &Configctl,
            models: &models,
            catalog: ferrowall_model::gettext::Catalog::english(),
        };
        let loaded = Model::load(&definition, &ctx)?;
        loaded.serialize_to_config(&mut config.document, &ctx, false, false)?;
    }
    config.save(&Revision {
        username: "root@127.0.0.1".into(),
        uri: "/api/core/model/test".into(),
        extra: Vec::new(),
        description: None,
        api_token: None,
    })
}

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let model = match args.iter().position(|arg| arg == "--model") {
        Some(at) if at + 1 < args.len() => {
            let class = args.remove(at + 1);
            args.remove(at);
            Some(class)
        }
        _ => None,
    };
    let path = PathBuf::from(args.first().map_or("/conf/config.xml", String::as_str));
    match save(&path, model.as_deref()) {
        Ok(backup) => {
            println!("{}", backup.display());
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("{}: {err}", path.display());
            ExitCode::FAILURE
        }
    }
}
