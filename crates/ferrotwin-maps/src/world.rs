//! The maths of the camera. Both maps draw Web Mercator: the world is a square, 1 across here, whose
//! scale grows away from the equator. A camera's metres become a share of that square, which is a
//! zoom level on Google's map and a rectangle on MapKit's.

use std::f64::consts::PI;

use crate::{MapCamera, MapsFrame};

/// The equator's length in metres, as Web Mercator has it.
const EQUATOR_M: f64 = 40_075_016.686;
/// Where the square ends, north and south.
const MAX_LATITUDE: f64 = 85.051_128;
/// Empty at each edge when fitting, as a share of the view: a pin stands up from its place.
const MARGIN: f64 = 0.15;
/// The closest a fit goes: one pin, or several at one address.
const CLOSEST_M: f64 = 1_000.0;

pub fn on_earth(latitude: f64, longitude: f64) -> bool {
    (-90.0..=90.0).contains(&latitude) && (-180.0..=180.0).contains(&longitude)
}

/// Metres across the whole square at this latitude.
fn world_m(latitude: f64) -> f64 {
    EQUATOR_M * latitude.clamp(-MAX_LATITUDE, MAX_LATITUDE).to_radians().cos()
}

/// East of the date line's far side: 0 to 1.
fn x(longitude: f64) -> f64 {
    (longitude + 180.0) / 360.0
}

/// South of the square's top: 0 to 1.
fn y(latitude: f64) -> f64 {
    let latitude = latitude.clamp(-MAX_LATITUDE, MAX_LATITUDE).to_radians();
    0.5 - latitude.tan().asinh() / (2.0 * PI)
}

fn latitude(y: f64) -> f64 {
    ((0.5 - y) * 2.0 * PI).sinh().atan().to_degrees()
}

/// -180 to 180, for a map that has been turned past the date line.
fn longitude(degrees: f64) -> f64 {
    if (-180.0..=180.0).contains(&degrees) { degrees } else { (degrees + 180.0).rem_euclid(360.0) - 180.0 }
}

pub fn frame(camera: MapCamera) -> MapsFrame {
    MapsFrame {
        latitude: camera.latitude.clamp(-MAX_LATITUDE, MAX_LATITUDE),
        longitude: camera.longitude,
        world: (camera.across_m / world_m(camera.latitude)).min(1.0),
    }
}

/// What a platform's map shows, in metres; None for what isn't a place.
pub fn camera(frame: MapsFrame) -> Option<MapCamera> {
    let longitude = longitude(frame.longitude);
    (on_earth(frame.latitude, longitude) && frame.world.is_finite() && frame.world > 0.0).then(|| MapCamera {
        latitude: frame.latitude,
        longitude,
        across_m: frame.world * world_m(frame.latitude),
    })
}

/// The least of the square that has every place in it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    x: f64,
    y: f64,
    wide: f64,
    tall: f64,
}

/// None without places.
pub fn bounds(places: impl Iterator<Item = (f64, f64)>) -> Option<Bounds> {
    let (mut xs, ys): (Vec<f64>, Vec<f64>) = places.map(|(lat, lon)| (x(lon), y(lat))).unzip();
    xs.sort_by(f64::total_cmp);
    let (first, last) = (*xs.first()?, *xs.last()?);
    // Around the world the short way: across the date line if the widest gap isn't there.
    let mut west = first;
    let mut gap = first + 1.0 - last;
    for pair in xs.windows(2) {
        if pair[1] - pair[0] > gap {
            gap = pair[1] - pair[0];
            west = pair[1];
        }
    }
    let wide = 1.0 - gap;
    let (top, bottom) = ys.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(top, bottom), y| (top.min(*y), bottom.max(*y)));
    Some(Bounds { x: west + wide / 2.0, y: (top + bottom) / 2.0, wide, tall: bottom - top })
}

/// The camera that has them all in a view this size, with a margin.
pub fn fit(bounds: Bounds, width: f64, height: f64) -> MapCamera {
    let centre = latitude(bounds.y);
    let room = 1.0 - 2.0 * MARGIN;
    let world = (bounds.wide / (width * room)).max(bounds.tall / (height * room)) * width.min(height);
    MapCamera {
        latitude: centre,
        longitude: longitude(bounds.x * 360.0 - 180.0),
        across_m: (world.min(1.0) * world_m(centre)).max(CLOSEST_M),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64, within: f64) {
        assert!((a - b).abs() <= within, "{a} isn't {b} (within {within})");
    }

    /// Google's zoom level: the world is 256 dp across at 0, and twice that at each next one.
    fn zoom(frame: MapsFrame, shorter: f64) -> f64 {
        (shorter / (256.0 * frame.world)).log2()
    }

    #[test]
    fn metres_are_googles_zoom_levels() {
        // Google's own figure: 156543.03392 m a dp at zoom 0 on the equator.
        let at = |latitude, across_m| zoom(frame(MapCamera { latitude, longitude: 0.0, across_m }), 320.0);
        near(at(0.0, 156_543.033_92 * 320.0 / 1024.0), 10.0, 1e-6);
        // At 60° a metre is twice as wide on the map.
        near(at(60.0, 156_543.033_92 * 320.0 / 2048.0), 10.0, 1e-6);
        near(at(51.5, 2_000.0), 13.93, 0.01);
    }

    #[test]
    fn a_camera_comes_back_as_it_went() {
        for (latitude, longitude, across_m) in [(51.5, -0.12, 2_000.0), (-33.86, 151.2, 350.0), (0.0, 180.0, 1e6), (84.0, -180.0, 5_000.0)] {
            let back = camera(frame(MapCamera { latitude, longitude, across_m })).unwrap();
            near(back.latitude, latitude, 1e-9);
            near(back.longitude, longitude, 1e-9);
            near(back.across_m, across_m, 1e-6);
        }
        // Wider than the world is the world; beyond the square's edge is its edge.
        assert_eq!(frame(MapCamera { latitude: 0.0, longitude: 0.0, across_m: 1e12 }).world, 1.0);
        assert_eq!(frame(MapCamera { latitude: 90.0, longitude: 0.0, across_m: 1e3 }).latitude, MAX_LATITUDE);
        near(camera(MapsFrame { latitude: 0.0, longitude: 190.0, world: 0.5 }).unwrap().longitude, -170.0, 1e-9);
        for bad in [(f64::NAN, 0.0, 0.5), (0.0, f64::INFINITY, 0.5), (0.0, 0.0, 0.0), (0.0, 0.0, f64::NAN)] {
            assert_eq!(camera(MapsFrame { latitude: bad.0, longitude: bad.1, world: bad.2 }), None, "{bad:?}");
        }
    }

    /// Where a place falls in the view: 0 to 1 across and down.
    fn place(camera: MapCamera, (lat, lon): (f64, f64), width: f64, height: f64) -> (f64, f64) {
        let frame = frame(camera);
        let unit = frame.world / width.min(height);
        let mut dx = x(lon) - x(frame.longitude);
        dx -= dx.round();
        (0.5 + dx / (unit * width), 0.5 + (y(lat) - y(frame.latitude)) / (unit * height))
    }

    fn fit(places: &[(f64, f64)], width: f64, height: f64) -> MapCamera {
        super::fit(bounds(places.iter().copied()).unwrap(), width, height)
    }

    #[test]
    fn a_fit_has_every_place_inside_the_margin() {
        let towns = [(51.5, -0.12), (48.85, 2.35), (52.37, 4.9), (55.95, -3.19)];
        let pacific = [(-17.7, 178.0), (-13.8, -171.8), (-21.2, -175.2)];
        let tall = [(60.0, 10.0), (-60.0, 10.5)];
        for places in [&towns[..], &pacific, &tall] {
            for (width, height) in [(360.0, 320.0), (320.0, 640.0), (900.0, 200.0)] {
                let camera = fit(places, width, height);
                let (mut least, mut most) = (1.0f64, 0.0f64);
                for at in places {
                    let (across, down) = place(camera, *at, width, height);
                    least = least.min(across).min(down);
                    most = most.max(across).max(down);
                }
                near(least, MARGIN, 1e-6);
                near(most, 1.0 - MARGIN, 1e-6);
            }
        }
        // The short way round: Fiji and Samoa are neighbours.
        let camera = fit(&pacific, 300.0, 300.0);
        assert!(camera.across_m < 3_000_000.0, "{camera:?}");
    }

    #[test]
    fn one_place_gets_a_kilometre() {
        assert_eq!(bounds(std::iter::empty()), None);
        let camera = fit(&[(51.5, -0.12)], 300.0, 300.0);
        near(camera.latitude, 51.5, 1e-9);
        near(camera.longitude, -0.12, 1e-9);
        assert_eq!(camera.across_m, CLOSEST_M);
        assert_eq!(fit(&[(1.0, 1.0), (1.0, 1.0)], 300.0, 300.0).across_m, CLOSEST_M);
    }
}
