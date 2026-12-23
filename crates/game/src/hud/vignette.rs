//! Full-screen red barrier-impact vignette gradient overlay.

use bevy::prelude::*;

/// Full-screen red edge vignette that flashes on barrier impacts.
#[derive(Component)]
pub struct ImpactVignette;

const VIGNETTE_RGB: (f32, f32, f32) = (0.92, 0.06, 0.04);

fn impact_vignette_gradient(flash: f32) -> BackgroundGradient {
    let (r, g, b) = VIGNETTE_RGB;
    let alpha = (flash * 0.62).clamp(0.0, 0.62);
    BackgroundGradient::from(RadialGradient::new(
        UiPosition::CENTER,
        RadialGradientShape::FarthestCorner,
        vec![
            ColorStop::new(Color::srgba(r, g, b, 0.0), Val::Percent(48.0)),
            ColorStop::new(Color::srgba(r, g, b, alpha * 0.45), Val::Percent(78.0)),
            ColorStop::new(Color::srgba(r, g, b, alpha), Val::Percent(100.0)),
        ],
    ))
}

/// Spawns the impact vignette beneath all other HUD panels.
pub(super) fn spawn_impact_vignette(commands: &mut Commands) {
    commands.spawn((
        crate::TrackSceneEntity,
        ImpactVignette,
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            top: Val::Px(0.0),
            width: Val::Percent(100.0),
            height: Val::Percent(100.0),
            ..default()
        },
        impact_vignette_gradient(0.0),
        Visibility::Hidden,
    ));
}

/// Updates the impact vignette's strength (`flash` in `0..=1`).
pub fn update_impact_vignette(
    flash: f32,
    query: &mut Query<(&mut BackgroundGradient, &mut Visibility), With<ImpactVignette>>,
) {
    for (mut gradient, mut vis) in query.iter_mut() {
        if flash > 0.0 {
            *gradient = impact_vignette_gradient(flash);
            vis.set_if_neq(Visibility::Inherited);
        } else {
            vis.set_if_neq(Visibility::Hidden);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn impact_vignette_gradient_clamps_alpha_stops() {
        let grad = impact_vignette_gradient(2.5);
        let Gradient::Radial(radial) = &grad.0[0] else {
            panic!("Expected radial gradient");
        };
        assert_eq!(radial.stops.len(), 3);
        assert!((radial.stops[0].color.alpha() - 0.0).abs() < 1e-6);
        assert!((radial.stops[1].color.alpha() - 0.62 * 0.45).abs() < 1e-5);
        assert!((radial.stops[2].color.alpha() - 0.62).abs() < 1e-5);

        let zero_grad = impact_vignette_gradient(-1.0);
        let Gradient::Radial(zero_radial) = &zero_grad.0[0] else {
            panic!("Expected radial gradient");
        };
        assert!((zero_radial.stops[2].color.alpha() - 0.0).abs() < 1e-6);
    }

    #[test]
    fn update_impact_vignette_toggles_visibility_with_flash() {
        let mut world = World::new();
        let entity = world
            .spawn((
                ImpactVignette,
                impact_vignette_gradient(0.0),
                Visibility::Hidden,
            ))
            .id();

        let mut query = world
            .query_filtered::<(&mut BackgroundGradient, &mut Visibility), With<ImpactVignette>>();
        update_impact_vignette(0.75, &mut query.query_mut(&mut world));
        assert_eq!(
            *world.get::<Visibility>(entity).unwrap(),
            Visibility::Inherited
        );

        update_impact_vignette(0.0, &mut query.query_mut(&mut world));
        assert_eq!(
            *world.get::<Visibility>(entity).unwrap(),
            Visibility::Hidden
        );
    }
}
