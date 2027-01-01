//! Runs the plugin's own tests with the core's.
#[path = "../app/plugins/pugskins/mod.rs"]
mod pugskins;

#[test]
fn can_be_made() {
    pugskins::PugSkins::new();
}
