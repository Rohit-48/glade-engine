//! Reads saved games from before version 2. They also contained the volumes.

use engine::{SavedGame, Settings, prelude::*};

/// Raise this when saved games change so much that old ones no longer fit, and extend `convert`.
pub const VERSION: u32 = 2;

#[derive(Deserialize)]
struct Version1 {
    volumes: Volumes,
    /// None until a game was started.
    game: Option<Progress>,
}

#[derive(Deserialize)]
struct Volumes {
    music: f32,
    ambience: f32,
    effects: f32,
}

#[derive(Deserialize)]
struct Progress {
    feet: Vec3,
    yaw: f32,
    lantern_awake: bool,
}

pub fn convert(version: u32, text: &str, settings: &mut Settings) -> Result<Option<SavedGame>> {
    anyhow::ensure!(version == 1, "there was never a version {version}");
    let old: Version1 = ron::from_str(text)?;
    let game = old.game.map(convert_progress).transpose()?;
    settings.set_volume("Music", old.volumes.music);
    settings.set_volume("Ambience", old.volumes.ambience);
    settings.set_volume("Effects", old.volumes.effects);
    Ok(game)
}

fn convert_progress(old: Progress) -> Result<SavedGame> {
    #[derive(Serialize)]
    struct Place {
        position: Vec3,
        rotation: Quat,
    }
    #[derive(Serialize)]
    struct Lit {
        lit: bool,
    }
    let place = Place {
        position: old.feet,
        rotation: Quat::from_rotation_y(old.yaw),
    };
    let lit = Lit {
        lit: old.lantern_awake,
    };
    let mut game = SavedGame::new(crate::game::SCENE);
    game.set("creature", "transform", &place)?;
    game.set("lantern", "lantern", &lit)?;
    Ok(game)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{app, creature, game::Glade, lantern};

    #[test]
    fn a_game_from_version_1_goes_on() {
        let text = "(version: 1, volumes: (music: 0.25, ambience: 0.5, effects: 1.0), game: \
                    Some((feet: (1.4427184, 0.10445838, 0.37511218), yaw: -1.1, lantern_awake: true)))";
        let mut settings = Settings::default();
        let saved = convert(1, text, &mut settings).unwrap().unwrap();
        let volumes = ["Music", "Ambience", "Effects"].map(|name| settings.volume(name));
        assert_eq!(volumes, [0.25, 0.5, 1.0]);

        let mut game = app().headless(Glade::default(), &[]).unwrap();
        game.load_game(saved).unwrap();
        let (feet, yaw) = creature::find(&game.world).unwrap();
        assert!(feet.distance(Vec3::new(1.44, 0.1, 0.375)) < 0.05, "{feet}");
        assert!((yaw + 1.1).abs() < 1e-3);
        assert!(lantern::is_awake(&game.world));
    }

    #[test]
    fn old_files_without_a_game_or_with_mistakes() {
        let settings = &mut Settings::default();
        let volumes = "volumes: (music: 0.1, ambience: 0.8, effects: 0.8)";
        let text = format!("(version: 1, {volumes}, game: None)");
        assert!(convert(1, &text, settings).unwrap().is_none());
        assert_eq!(settings.volume("Music"), 0.1);
        assert!(convert(1, "(version: 1, volume: 0.8)", settings).is_err());
    }
}
