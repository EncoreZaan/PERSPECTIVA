# Audit de SketCraft

- Dépôt trouvé et vérifié : https://github.com/NakaSato/sketcraft
- Version lue : `1e989de68af56add9fecbd68f99f9faebc3b1315`

## Structure

Édition 2024, Rust 1.95 au minimum, egui **0.37** et wgpu 30, avec des copies modifiées d'egui-wgpu et de winit. Caisses : `derive`, `doc`, `engine`, `geom`, `gpu`, `io`, `kernel`, `mcp`, `mesh`, `profile`, `render`, `sketch`, `skp`, `smlib`, `step`, `testkit`, `ui-egui`. Applications bureau, ligne de commande et web. Dérive de SolidCraft et dépend du dépôt git `tangency-labs/solidcore`.

## Utile pour PERSPECTIVA

| Élément | Intérêt |
| --- | --- |
| `sketcraft-skp::import_skp(octets, nom)` | lecteur SketchUp en Rust pur ; sommets, arêtes, faces, objets et balises, en mètres, Z vers le haut |
| `sketcraft-io` | glTF et OBJ |

`geom::hlr` calcule des parties cachées exactes, mais **en projection orthographique et sur des solides B-rep** : inutilisable pour une perspective. La méthode de PERSPECTIVA est donc écrite ici.

## Licence

MIT OU Apache-2.0 ; `solidcore` est sous Apache-2.0.

## Compatibilité web

`cargo check` de `sketcraft-geom`, `sketcraft-skp` et `sketcraft-io` pour `wasm32-unknown-unknown` : **réussi**. Exécution dans un navigateur non essayée.

## Recommandation

- Prendre `sketcraft-skp` à commit figé pour l'import SketchUp, derrière une option de compilation, dans un adaptateur isolé.
- Ne pas partager l'interface : egui 0.37 et 0.38 ne se mélangent pas.

## Risques

- Dépendances git non publiées sur crates.io : `deny.toml` les refuse aujourd'hui, il faudra une exception explicite.
- Le script de construction de `skp` compile un outil de contrôle en C++ sur ordinateur.
- Le format SKP est propriétaire : la lecture peut casser à chaque version de SketchUp.
