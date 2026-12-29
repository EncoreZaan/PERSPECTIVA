# Connecter une IA (MCP)

PERSPECTIVA parle [MCP](https://modelcontextprotocol.io), le protocole commun à Claude, Antigravity, OpenCode, Codex, Gemini CLI, Cursor et VS Code. Le serveur est en Rust et utilise le même moteur que l'application.

## Deux façons

| | Serveur seul | Dans la fenêtre ouverte |
| --- | --- | --- |
| Lancement | l'IA démarre `perspectiva-mcp` toute seule | `perspectiva-desktop --mcp` |
| Transport | entrée/sortie standard | `http://127.0.0.1:7878/mcp` |
| Résultat | fichiers et images renvoyés à l'IA | la fenêtre change sous vos yeux, tout s'annule |

## Réglages prêts à coller

```sh
cargo build --release -p perspectiva-mcp
target/release/perspectiva-mcp config                  # tous les clients
target/release/perspectiva-mcp config opencode         # un seul
target/release/perspectiva-mcp config claude-code --http   # vers la fenêtre ouverte
```

Clients : `claude-code`, `claude-desktop`, `antigravity`, `opencode`, `codex`, `gemini-cli`, `cursor`, `vscode`. La commande affiche le réglage avec le vrai chemin du programme et le fichier où le mettre ; elle ne modifie rien.

## Outils

| Domaine | Outils |
| --- | --- |
| Projet | `new_project` `get_project` `load_project` `open_project` `save_project` `undo` `redo` |
| Modèle | `set_volume` `list_objects` `add_objects` `update_object` `duplicate_object` `remove_objects` `add_openings` `update_opening` `remove_opening` `set_visibility` |
| Observateur | `compose_view` `set_observer` `move_observer` `look_at` |
| Dessin | `set_construction` `set_line_style` `set_sheet` |
| Résultat | `render_drawing` `drawing_report` `hand_drawing_guide` `project_points` `vanishing_point` `export_drawing` `export_all_views` |

Plus deux modèles de demande et trois ressources. Exemple de demande : « Fais une chambre de 4 × 3,5 m avec un lit et une fenêtre à l'est, vue à deux points à 45°, puis exporte le PDF dans tel dossier. »

## Sécurité

- Le serveur HTTP n'écoute que cet ordinateur et refuse toute requête venant d'une page web (en-tête `Origin`).
- Les fichiers se donnent en chemin absolu, avec la bonne extension ; rien n'est écrasé sans demande explicite.
- Les valeurs reçues sont contrôlées comme celles d'un fichier : une valeur hors limites est refusée avec son explication, et le projet reste inchangé.
- La version web n'a pas de serveur MCP : un navigateur ne peut pas en héberger.
