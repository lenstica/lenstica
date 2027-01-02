//! Files Lenstica reads and writes: safe writes with a backup of the
//! original, its own state files, and minimal, format-preserving edits of
//! the config files it writes directly (TOML via `toml_edit`, top-level YAML
//! scalars), plus readers for the formats it only scans (INI-style `.npmrc`
//! and `pip.conf`, JSON with comments).

mod ini;
mod io;
mod jsonc;
mod key;
mod state;
mod toml_doc;
mod yaml;

pub use ini::{ini_check, ini_get, ini_literal, ini_put, ini_section_at};
pub use io::{
    drop_backup, read_backup, read_json, read_optional, remove, resolve, rewrite, unique_suffix,
    write_atomic, write_state,
};
pub use jsonc::jsonc_to_json;
pub use key::Key;
pub use state::{read_state, read_state_or_default, save_json, with_state_lock};
pub use toml_doc::{
    toml_check, toml_get, toml_has_table, toml_literal, toml_remove, toml_set, toml_table_at,
};
pub use yaml::{yaml_check, yaml_get_top, yaml_literal_top, yaml_remove_top, yaml_set_top};
