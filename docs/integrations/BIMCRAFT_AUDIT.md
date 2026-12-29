# Audit de BIMCraft

- Dépôt : https://github.com/IPedrax/BIMCraft
- Version lue : `7744d2a3b1baacfa7a51d754cac2f4d04c61d759` (v1.0.0-pre.1)

## Structure

Espace de travail Cargo, édition 2024, Rust 1.95 au minimum, egui 0.38. Applications `bimcraft` et `bimcraft-cli`. Caisses : `core` (environ 590 000 lignes), `ui-egui` (environ 333 000), `rvt` (environ 22 000), `dwg`, `assistant`, `cowork`, `geofetch`, `i18n`, `plugin`, `plugin-sdk`, `pyaddins`, `ui-rune`, `update`.

## Utile pour PERSPECTIVA

| Élément | Intérêt |
| --- | --- |
| `gltf::export(&Model)` | GLB en mètres, Y vers le haut, un nœud par élément avec identifiant, GUID et catégorie |
| `import::ifc`, `ifc::export*` | lecture et écriture IFC |
| `mesh_in::{obj, gltf}` | lecture de maillages |
| `Session::execute` | commandes scriptables |

Interne en **millimètres**, Z vers le haut.

`view3d::Camera` fait de la perspective, mais pour l'écran : arêtes lues dans un tampon de pixels. Pas utilisable pour un tracé exact, et inutile ici.

## Licence

MIT OU Apache-2.0 pour l'ensemble. Exceptions : `bimcraft-rvt` est sous Apache-2.0 seule ; `dwg` s'appuie sur `acadrust` (MPL-2.0).

## Compatibilité web

`cargo check -p bimcraft-core --no-default-features --target wasm32-unknown-unknown` **échoue** sur la machine d'essai : une dépendance compile du C et réclame `clang`. Non essayé avec clang installé.

## Recommandation

**Échanger par fichier GLB, sans dépendre de la caisse.** PERSPECTIVA reste léger et compatible iPad, et tout logiciel exportant du GLB est servi en même temps. Une fois l'import réalisé, une IA branchée sur les deux serveurs MCP pourra exporter de l'un et importer dans l'autre.

## Risques

- Version préliminaire, interfaces mouvantes : figer le commit si une caisse est un jour utilisée.
- Dépendre de `core` alourdirait beaucoup la compilation.
- Les champs `extras` du GLB ne sont pas une norme : l'import doit fonctionner sans eux.
