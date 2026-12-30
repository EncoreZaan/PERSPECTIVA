# BIMCraft et SketchCraft

PERSPECTIVA reste un logiciel à part, relié aux deux autres. Il n'y a pas de copie modifiée de BIMCraft ni de SketchCraft : ce sont les logiciels d'autres équipes, qui se mettent à jour seuls, et une copie serait dépassée à chaque version. Le lien passe par ce qu'ils offrent à tous.

| Sens | BIMCraft | SketchCraft |
| --- | --- | --- |
| Lire ce qui est ouvert | port de contrôle local de la fenêtre | modèle vivant `live.sketchcraft`, écrit à chaque geste |
| Lire un projet enregistré | fichier, converti par le programme installé | fichier |
| Poser un dessin | groupe de détail sur une feuille | feuille et ses traits |
| Boutons | extension WebAssembly écrite en Rust | extension JavaScript, seul langage accepté |

## S'en servir

1. Ouvrir le projet dans BIMCraft ou SketchCraft. Dans BIMCraft, `File > Settings > Agents` : **Listen**, et **Allow agents to edit** pour recevoir des dessins.
2. Dans PERSPECTIVA, menu **BIMCraft et SketchCraft** → **Ouvrir en direct**.
3. Chaque caméra placée là-bas devient une vue. **Mettre ce dessin sur une feuille** l'y pose ; un dessin déjà posé est remplacé là où il a été déplacé, et s'annule en un pas. **Garder les feuilles à jour** refait seul les dessins déjà posés, quand ils changent.
4. **Boutons PERSPECTIVA dans…** ajoute les extensions, visibles au démarrage suivant du logiciel. Décocher les retire. **Ouvrir PERSPECTIVA quand un bouton le demande** le fait répondre même fermé (Windows). En ligne de commande : `perspectiva-desktop --extensions install` ou `remove`.

| Bouton | Effet |
| --- | --- |
| BIMCraft : Mettre les perspectives sur des feuilles | une feuille par caméra, que PERSPECTIVA remplit |
| BIMCraft : Œil à 1,60 m | met les caméras placées à hauteur de personne à 1,60 m au-dessus de leur niveau |
| BIMCraft : Verticales droites | met le regard des caméras à l'horizontale |
| SketchCraft : placer une caméra | deux clics : où l'on se tient, ce que l'on regarde |
| SketchCraft : dessin sur une feuille | demande le dessin d'une scène |

## Règles

- **Le calcul reste ici.** Les extensions placent des caméras et notent une demande ; aucune ne projette ni ne trace.
- Une caméra donne l'œil, le regard et l'objectif. Le sol est celui trouvé sous l'œil par un rayon vertical dans la maquette ; la hauteur d'œil est comptée depuis lui.
- Une caméra déplacée là-bas déplace la vue. Les réglages de traits, cotes et retouches faits ici restent. Une vue supprimée ici ne revient pas.
- Fenêtre fermée : PERSPECTIVA suit le fichier enregistré. « Enregistrer sous » est suivi si la maquette est la même ; un autre projet ouvert dans la fenêtre ne remplace jamais celui-ci.
- Le dessin posé sur une feuille est le `Drawing` de l'export, aux mêmes couleurs et épaisseurs. Une feuille n'est refaite que si on le demande.
- **Feuilles gardées à jour** : choix retenu pour chaque maquette, non coché au départ. Un dessin n'est refait que si son encre a changé, après 10 secondes sans rien faire ici ni là-bas. Un dessin effacé là-bas ne revient pas. Après une annulation dans BIMCraft, rien n'est posé avant l'action suivante, pour ne pas empêcher de rétablir. À l'ouverture d'un projet, les dessins sont refaits une fois : rien ne dit s'ils sont à jour.
- **Le veilleur** est PERSPECTIVA lancé sans fenêtre par Windows (`--attendant`), si on l'a coché. Il ne fait que lire, une demande n'ouvre la fenêtre qu'une fois, et celles d'avant l'ouverture du projet ne comptent pas. Il se repose tant qu'une fenêtre est ouverte, s'arrête dès qu'on décoche, et part avec la désinstallation. La fenêtre qu'il ouvre (`--live`) garde les vues du dernier projet si c'est la même maquette.
- Seuls nos deux fichiers sont écrits dans le dossier des extensions, et seuls eux sont retirés, aussi à la désinstallation.

## Limites

- Une extension n'a pas le droit de lancer un programme : sans la case à cocher, PERSPECTIVA doit être déjà ouvert pour répondre aux boutons.
- Une fenêtre de PERSPECTIVA ouverte sur un autre projet ne répond pas aux boutons et n'est pas remplacée : ouvrir le projet en direct.
- Un cadrage décalé (`shift`) n'existe pas dans une caméra BIMCraft ou SketchCraft : elle reprend l'œil et le regard, pas le décentrement.
- Les traits bout à bout sont réunis en lignes brisées avant l'envoi. Ensuite, un dessin en prend au plus 13 000 dans BIMCraft et 40 000 dans SketchCraft. Au-delà, c'est dit et rien n'est posé.
- Au-delà de 9 000 traits, un dessin occupe plusieurs groupes dans BIMCraft, `PERSPECTIVA <vue>` puis `… (suite 2)`. Ils sont remplacés et effacés ensemble. Le temps de BIMCraft croît comme le carré du nombre d'éléments : c'est lui qui fixe la limite, environ 15 secondes pour un très grand dessin.
- BIMCraft refuse un trait de 1 mm ou moins : il est repassé sur lui-même, sans changer ce qui se voit. SketchCraft ne sait pas incliner un texte : un texte incliné y est tracé en contours de lettres, qui ne se corrigent plus comme du texte.
- Une vue 3D de BIMCraft sans perspective n'est pas prise. Une caméra hors des limites de PERSPECTIVA (objectif ou inclinaison extrême) est signalée, pas dessinée.
- Un navigateur, donc un iPad, ne parle pas aux autres logiciels : il lit les caméras du fichier, ou montre ce que suit un ordinateur ([IPAD](IPAD.md)).

## Fabriquer et essayer

`integrations/bimcraft` a son propre espace de travail ; `sdk/` est le kit de BIMCraft 0.12.0, tel quel, avec ses licences. `sh integrations/bimcraft/build.sh` refait `perspectiva.wasm`, embarqué dans PERSPECTIVA. Essais : `cargo test` dans ce dossier ; fausse fenêtre BIMCraft dans `perspectiva-project` ; `sketchcraft check-plugin` pour l'autre.
