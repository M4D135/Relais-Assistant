//! Connecteur fictif pour les essais locaux, sans accès à un produit.
mod common;
fn main() {
    common::serve("wapt")
}
