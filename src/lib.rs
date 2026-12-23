pub mod addins;
pub(crate) mod arrange;
pub mod atomic;
pub mod camera;
pub mod camera_stream;
pub mod compose;
pub mod device;
pub mod geometry;
pub mod i18n;
pub mod import;
pub mod inkscape;
pub mod instance;
pub mod lab;
// Objektivkalibrierung mit Schachbrett (calibration.npz, für visicutr-lenscal)
// ist abgeschaltet: Auf der FAU-Laserkamera erhöhte sie nur den Fehler
// (≈ 0,3 mm → ≈ 1,1 mm); die Kreuze der Kamerakalibrierung bestimmen die
// Verzeichnung genauer.
// pub mod lens_calibration;
pub mod ltt;
pub mod mapping;
pub mod material_test;
pub mod materials;
pub mod overlap;
pub mod project;
pub mod raster;
pub mod remnant;
pub mod selection;
pub mod session;
pub mod shift_calibration;
pub mod svg;
pub(crate) mod svg_edit;
pub mod svg_import;
pub mod timeline;
pub mod unassigned;
pub mod update;
pub mod vectorize;
