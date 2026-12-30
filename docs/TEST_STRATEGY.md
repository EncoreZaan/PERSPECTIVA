# Tests

Principe : vérifier par un autre chemin que le code testé.

| Quoi | Comment |
| --- | --- |
| Projection | valeurs calculées à la main ; PF1 et PF2 vus de l'œil à angle droit ; en 3 points, point principal à l'orthocentre du triangle des PF ; PF retrouvé comme limite de projections |
| Parties cachées | comparaison avec un lancer de rayons indépendant (Möller–Trumbore) |
| Construction | chaque fuyante passe par son PF (10⁻⁶ mm), LH contient PF1 et PF2, graduations de LT égales, même dessin si toute la scène est déplacée et tournée |
| Export | échelle du papier, calques, structure des fichiers |
| Maquettes | bâtiment construit à la main, tourné et déplacé, dont les cotes sont connues ; maison d'exemple de BIMCraft : ses quatre pièces ont les surfaces que BIMCraft donne lui-même |
| Projet | relecture exacte, fichiers `fixtures/`, refus des valeurs fausses, annulation |
| MCP | le vrai programme, interrogé par entrée/sortie standard et par HTTP |
| Interface | la vraie interface, sans fenêtre, sur la carte graphique : bureau, iPad, téléphone ; accessibilité des commandes contrôlée |

Les tests d'interface passent l'un après l'autre : ouvrir plusieurs cartes graphiques virtuelles à la fois fait planter le pilote DirectX 12 de certaines machines. L'application n'en ouvre qu'une.

`PERSPECTIVA_SCREENSHOTS=<dossier existant>` garde les images de l'interface.

## Sur GitHub

Chaque envoi relance format, clippy, tests, licences, version web et version Windows (`.github/workflows/ci.yml`). L'onglet Actions garde les programmes Windows, le site web prêt à publier et les captures de l'interface.

## À la main, avant une version

- Application web dans un navigateur, avec puis sans WebGPU, puis serveur coupé ; y glisser `fixtures/bimcraft/maison.bimc`.
- **iPad réel** : toucher, zoom à deux doigts, enregistrement d'un fichier, ouverture hors ligne.
- Un DXF dans un logiciel de CAO, un PDF imprimé et mesuré.
