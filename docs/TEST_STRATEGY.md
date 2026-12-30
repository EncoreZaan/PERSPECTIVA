# Tests

Principe : vérifier par un autre chemin que le code testé.

| Quoi | Comment |
| --- | --- |
| Projection | valeurs calculées à la main ; PF1 et PF2 vus de l'œil à angle droit ; en 3 points, point principal à l'orthocentre du triangle des PF ; PF retrouvé comme limite de projections |
| Parties cachées | comparaison avec un lancer de rayons indépendant (Möller–Trumbore) |
| Construction | chaque fuyante passe par son PF (10⁻⁶ mm), LH contient PF1 et PF2, graduations de LT égales, même dessin si toute la scène est déplacée et tournée |
| Points de mesure, œil rabattu | tracé au compas : M à la distance PF–œil rabattu ; deux mètres portés sur LT arrivent sur le point de l'espace à deux mètres |
| Plans inclinés | point de fuite comparé à la projection d'un point très lointain de la pente |
| Cercles | chaque point de la courbe, ramené sur le sol par le rayon visuel, est à un rayon du centre |
| Ombres | comparées à un lancer de rayons vers la lumière ; tache de soleil d'une fenêtre trouvée à la main |
| Export | échelle du papier, calques, structure des fichiers |
| BIMCraft et SketchCraft | fausse fenêtre BIMCraft qui répond comme la vraie : direct, fermeture, « Enregistrer sous », autre projet ouvert ; extensions posées puis retirées d'un dossier à part ; à la main, avec les vrais logiciels sur des copies |
| Maquettes | bâtiment construit à la main, tourné et déplacé, dont les cotes sont connues ; maison d'exemple de BIMCraft : ses quatre pièces ont les surfaces que BIMCraft donne lui-même |
| SketchUp, OBJ, SketchCraft | fichiers dont les dimensions sont connues, unités et axes différents |
| Suivi | un vrai fichier modifié sur le disque, à moitié écrit, supprimé, remis |
| Projet | relecture exacte, fichiers `fixtures/`, refus des valeurs fausses, annulation |
| MCP | le vrai programme, interrogé par entrée/sortie standard et par HTTP |
| Installation | le vrai programme dans un dossier et un registre d'essai : installer, mettre à jour, retirer ; Windows relit les raccourcis |
| Traits à l'écran | la même page dessinée par la carte graphique et par egui, à six zooms, trait allumé, calque masqué, épaisseur changée : moins d'un pixel sur 200 diffère |
| Calcul à côté de la fenêtre | document changé plus vite qu'il n'est dessiné : le dernier dessin est celui du dernier document |
| Interface | la vraie interface, sans fenêtre, sur la carte graphique : bureau, iPad, téléphone ; accessibilité des commandes contrôlée |

Les tests d'interface passent l'un après l'autre : ouvrir plusieurs cartes graphiques virtuelles à la fois fait planter le pilote DirectX 12 de certaines machines. L'application n'en ouvre qu'une.

`PERSPECTIVA_SCREENSHOTS=<dossier existant>` garde les images de l'interface.

## Sur GitHub

Chaque envoi relance format, clippy, tests, licences, version web et version Windows (`.github/workflows/ci.yml`). L'onglet Actions garde les programmes Windows, le site web prêt à publier et les captures de l'interface.

## À la main, avant une version

- Application web dans un navigateur, avec puis sans WebGPU, puis serveur coupé ; y glisser `fixtures/bimcraft/maison.bimc`.
- Programme d'installation : installer, ouvrir par le menu Démarrer, mettre à jour, désinstaller.
- **iPad réel** : toucher, zoom à deux doigts, enregistrement d'un fichier, ouverture hors ligne.
- Un DXF dans un logiciel de CAO, un PDF imprimé et mesuré.
