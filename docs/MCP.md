# Connecter une IA (MCP)

PERSPECTIVA parle [MCP](https://modelcontextprotocol.io), le protocole commun à Claude, Antigravity, OpenCode, Codex, Gemini CLI, Cursor et VS Code. Le serveur est en Rust et utilise le même moteur que l'application.

## Deux façons

| | Serveur seul | Dans la fenêtre ouverte |
| --- | --- | --- |
| Lancement | l'IA démarre `perspectiva-mcp` toute seule | `perspectiva-desktop --mcp` |
| Transport | entrée/sortie standard | `http://127.0.0.1:7979/mcp` |
| Résultat | fichiers et images renvoyés à l'IA | la fenêtre change sous vos yeux, tout s'annule |

## Réglages prêts à coller

Avec le programme d'installation Windows, les deux programmes sont dans `%LOCALAPPDATA%\Programs\PERSPECTIVA`, et le menu Démarrer a une entrée « PERSPECTIVA avec une IA » qui ouvre la fenêtre avec son serveur. Sinon : `cargo build --release -p perspectiva-mcp`, puis dans `target/release` :

```sh
perspectiva-mcp config                      # tous les clients
perspectiva-mcp config opencode             # un seul
perspectiva-mcp config claude-code --http   # vers la fenêtre ouverte
```

Clients : `claude-code`, `claude-desktop`, `antigravity`, `opencode`, `codex`, `gemini-cli`, `cursor`, `vscode`. La commande affiche le réglage avec le vrai chemin du programme et le fichier où le mettre ; elle ne modifie rien.

## Outils

| Domaine | Outils |
| --- | --- |
| Projet | `new_project` `get_project` `load_project` `open_project` `save_project` `undo` `redo` |
| Maquette importée | `recent_models` `import_model` `follow_model` `adjust_model` `survey_model` |
| BIMCraft et SketchCraft ouverts | `open_live` `send_to_sheet` `send_camera` `program_buttons` |
| iPad | `show_on_tablet` |
| Vues et caméras | `list_views` `place_camera` `frame_room` `orient_view` `duplicate_view` `open_view` `rename_view` `remove_view` |
| Modèle fait ici | `set_volume` `list_objects` `add_objects` `update_object` `duplicate_object` `remove_objects` `add_openings` `update_opening` `remove_opening` `set_visibility` |
| Observateur | `suggest_views` `compose_view` `set_observer` `move_observer` `look_at` |
| Dessin | `cut_view` `update_cut` `set_construction` `set_line_style` `set_light` `set_sheet` |
| Par-dessus | `list_corners` `add_dimensions` `add_notes` `add_circles` `draw_stroke` `erase` `list_annotations` `remove_annotation` `clear_annotations` |
| Résultat | `render_drawing` `drawing_report` `hand_drawing_guide` `construction_stages` `render_construction_board` `export_construction_boards` `export_exercise` `project_points` `vanishing_point` `export_drawing` `export_all_views` |

Plus deux modèles de demande et trois ressources. Exemples de demande : « Ouvre `C:\projets\maison.bimc`, fais une vue à 45° de chaque pièce à 1,60 m et exporte-les en PDF » ; « Fais une chambre de 4 × 3,5 m avec un lit et une fenêtre à l'est, vue à deux points à 45°, puis exporte le PDF dans tel dossier. »

`recent_models` donne les maquettes ouvertes dernièrement dans BIMCraft et SketchCraft. `import_model` lit `.skp`, `.obj`, `.sketchcraft` et `.glb` sans rien d'autre, et `.bimc`, `.bimcraft`, `.ifc` et `.rvt` par BIMCraft, qui doit être installé. Avec `follow`, le dessin se refait à chaque enregistrement de la maquette. `keep_views` remplace la maquette par une version plus récente en gardant les vues.

`open_live` prend le projet ouvert dans la fenêtre de BIMCraft ou SketchCraft : ses changements arrivent sans enregistrer et ses caméras deviennent des vues. `send_to_sheet` y pose le dessin sur une feuille, `send_camera` y place la caméra d'une vue, `program_buttons` installe ou retire les boutons PERSPECTIVA, et avec `open_when_asked` le fait s'ouvrir à leur demande. `follow_model` avec `keep_sheets` garde les feuilles à jour. Détail : [LINKS](LINKS.md).

`set_construction` avec `everything` montre tous les traits de construction d'un coup (`undo` rend les réglages d'avant) ; `strength` (0 à 2) et `group_strengths` (0 à 1) règlent les opacités ; `sketch` met le croquis de plan dans le coin ou l'enlève ; `side` donne le côté des carrés en mètres, 0 pour le laisser choisir. Méthode : [CONSTRUCTION](CONSTRUCTION.md).

`show_on_tablet` montre le projet sur un iPad du même Wi-Fi, qui suit ce que fait l'IA : [IPAD](IPAD.md). À n'appeler que si la personne le demande.

## Sécurité

- Le serveur HTTP n'écoute que cet ordinateur et refuse toute requête venant d'une page web (en-tête `Origin`).
- Les fichiers se donnent en chemin absolu, avec la bonne extension ; rien n'est écrasé sans demande explicite.
- Les valeurs reçues sont contrôlées comme celles d'un fichier : une valeur hors limites est refusée avec son explication, et le projet reste inchangé.
- La version web n'a pas de serveur MCP : un navigateur ne peut pas en héberger.
