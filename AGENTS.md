# Règles pour toute personne ou IA qui modifie ce dépôt

Où en est le projet et par où reprendre : [AVANCEMENT](docs/AVANCEMENT.md), à tenir à jour à chaque chantier fini.

**À la fin de chaque chantier, sans attendre qu'on le demande** : écrire dans AVANCEMENT ce qui est fait, essayé, pas essayé, ce qui reste et les pièges, puis envoyer sur `main`. Une nouvelle discussion doit pouvoir reprendre avec ce seul document.

## Obligatoire

1. **Rust uniquement** pour l'application. Ni React, ni TypeScript, ni Electron, ni Tauri. Deux exceptions, imposées de l'extérieur : `apps/perspectiva-web/assets/sw.js`, qui garde les fichiers hors ligne dans un navigateur, et `integrations/sketchcraft/main.js`, car SketchCraft ne prend ses extensions qu'en JavaScript. Elles restent courtes et ne calculent rien du dessin.
2. **Séparation des modules** : voir [ARCHITECTURE](docs/ARCHITECTURE.md). Pas de géométrie dans l'interface, pas de calcul d'architecture dans le rendu, pas de projection dans l'import. L'export part du `Drawing` calculé.
3. **Aucune fausse ligne de construction, aucun faux résultat de projection.** Une ligne qui ne peut pas être calculée n'est pas tracée.
4. Calculs géométriques en `f64`, mètres, Z vers le haut, repère direct. Le `f32` n'existe qu'à l'entrée de la carte graphique.
5. **Pas de `unwrap`, `expect` ni `panic!`** hors des tests (clippy le refuse), pas de `unsafe` (le compilateur le refuse). Les erreurs sont des `Result` typés.
6. Toute règle mathématique a un test qui la vérifie par un autre chemin que le code testé. Ne pas élargir une tolérance pour faire passer un test.
7. Documenter les algorithmes importants là où ils sont, et dans `docs/`.
8. Une dépendance doit être nécessaire et de licence acceptée par `deny.toml`.
9. Bureau **et** WebAssembly doivent compiler.
10. **Ne pas casser le format de projet sans le dire** : augmenter `SCHEMA`, savoir lire l'ancien, mettre à jour `fixtures/` et [FILE_FORMAT](docs/FILE_FORMAT.md).
11. Ne jamais déclarer terminée une fonction qui n'a pas été essayée.

## Avant de rendre un travail

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo check -p perspectiva-web --target wasm32-unknown-unknown
cargo deny check licenses bans sources
```

Après un changement visible, regarder l'interface : `PERSPECTIVA_SCREENSHOTS=<dossier existant> cargo test -p perspectiva-ui`.

Après un changement dans `integrations/bimcraft` : ses essais (`cargo test` dans ce dossier), puis `sh integrations/bimcraft/build.sh`, qui refait le module embarqué.

## Conventions

- Code et commentaires en anglais, interface et documentation en français.
- Un commentaire dit pourquoi, pas ce que la ligne fait déjà.
- Une action ajoutée à l'interface doit aussi exister en MCP, et passer par `Session::edit` ou `Session::replace` pour être annulable.
- Une nouvelle caisse n'est créée que lorsqu'elle a un contenu.
