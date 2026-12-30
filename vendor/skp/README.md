# Lecteur SketchUp

Copie de `crates/skp` de [SketCraft](https://github.com/NakaSato/sketcraft), révision
`1e989de68af56add9fecbd68f99f9faebc3b1315`, sous licence MIT ou Apache-2.0 (`LICENSE-MIT`,
`LICENSE-APACHE`). Ce lecteur est lui-même un portage en Rust d'OpenSKP, sous licence MIT
(`LICENSE-openskp`).

Il est copié ici, et non pris comme dépendance, parce que le dépôt d'origine contient toute une
application. Ce qui a été changé :

- le lecteur C++ d'origine, qui ne servait qu'à comparer les deux dans les tests, n'est pas repris :
  il ne reste que du Rust ;
- l'opacité et le nom des matières sont lus en plus (`Model::materials`, `face_materials`), dans les
  deux formats. `glass-2017.skp` et `glass-2021.skp` viennent des essais d'OpenSKP ;
- `Cargo.toml` suit les versions de cet espace de travail.

Pour le mettre à jour : recopier `src/` et `tests/fixtures/`, retirer le module `parity`, et lancer
`cargo test -p sketcraft-skp`.
