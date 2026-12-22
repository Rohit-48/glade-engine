//! Style values, loaded from `assets/style.ron` and editable while the program runs.

use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::color::Color;

/// Written at the top of the file when saving, because saving drops other comments.
const HEADER: &str = "\
// Every value that shapes the look. Colours are sRGB hex, as in any colour picker.
// The meaning of each value is documented in src/style.rs.
// \"Save style\" in the F1 panel rewrites this file, so comments added here will be lost.
";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Style {
    /// Fills the screen where nothing is drawn.
    pub background: Color,
}

impl Style {
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("could not read {}", path.display()))?;
        ron::from_str(&text).with_context(|| format!("could not parse {}", path.display()))
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        std::fs::write(path, self.to_text()?)
            .with_context(|| format!("could not write {}", path.display()))
    }

    fn to_text(&self) -> Result<String> {
        let body = ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::new().new_line("\n"))?;
        Ok(format!("{HEADER}{body}\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_file_survives_saving_and_loading() {
        let style = Style::load(&crate::asset_path("style.ron")).unwrap();
        let path = std::env::temp_dir().join(format!("glade-style-{}.ron", std::process::id()));
        style.save(&path).unwrap();
        let loaded = Style::load(&path);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(loaded.unwrap(), style);
    }
}
