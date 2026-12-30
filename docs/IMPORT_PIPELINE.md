# Import de maquettes

```mermaid
graph LR
  B[".bimc .bimcraft"] --> C[BIMCraft] --> G[GLB]
  F[".glb"] --> G
  K[".skp .obj .sketchcraft"] --> P["parts : faces et groupes"] --> G
  G --> A["perspectiva-import"] --> O[Objets en mètres, Z en haut] --> S["survey : axes, étages, pièces"] --> V[Première vue]
```

Rien à régler : l'utilisateur ouvre un fichier et voit un dessin. L'import ne contient aucune projection.

## GLB

`perspectiva-import` lit les maillages avec la caisse `gltf`, applique les transformations des nœuds, passe de Y en haut à Z en haut, écarte les triangles plats et refuse les valeurs non finies. Un nœud avec maillage devient un objet, avec son nom, son identifiant et sa catégorie.

La catégorie vient des `extras` de BIMCraft quand ils existent, sinon des mots du nom (français et anglais). Une maquette sans aucune catégorie marche aussi : tout peut alors fermer une pièce.

## BIMCraft

BIMCraft sait déjà lire ses projets et les convertir en GLB. PERSPECTIVA s'en sert sans en dépendre :

| | Moyen | Condition |
| --- | --- | --- |
| Ordinateur | le programme `bimcraft-cli`, sur une copie du projet | BIMCraft installé ; sinon un message le dit. `PERSPECTIVA_BIMCRAFT` indique un autre emplacement |
| Navigateur, iPad | le moteur de BIMCraft compilé en WebAssembly (`converters/bimc`), dans un worker | rien à installer ; 32 Mo chargés au premier projet ouvert, puis gardés pour travailler sans réseau |
| Application iPad | le même moteur, compilé avec elle | rien |

Le fichier d'origine n'est jamais modifié et rien n'est envoyé. Les trois lisent aussi `.ifc` et `.rvt`.

**Revit** : BIMCraft lit murs, sols et ouvertures, mais une famille (meuble, sanitaire) y devient une boîte à ses dimensions. Pour le vrai mobilier, exporter de Revit en IFC. Un navigateur refuse un `.rvt` de plus de 100 Mo : le moteur de Safari s'est arrêté sur deux fichiers de 144 et 183 Mo. L'application iPad n'a pas été essayée sur de tels fichiers.

**Limite** : BIMCraft exporte ce que montre sa vue 3D par défaut. Ce qui y est masqué n'arrive pas dans PERSPECTIVA.

### Refaire le convertisseur web

Rarement : quand `converters/bimc` change. Le workflow « Convertisseur web » de GitHub (`.github/workflows/converter.yml`, à lancer à la main, environ 2 heures) le compile avec de la mémoire d'appoint et donne `bimc-web.tar.gz`.

1. L'essayer : un `.bimc`, un `.ifc` et un `.rvt`, avec WebKit.
2. Le joindre à une nouvelle version du dépôt, `convertisseur-bimc-N`, sans la marquer comme la dernière.
3. Changer `CONVERTER` et `CONVERTER_SHA256` dans `.github/workflows/ci.yml` : l'intégration continue le télécharge, contrôle son empreinte et l'ajoute au site.

`navigateur.patch` corrige le moteur pour un navigateur, qui n'a ni horloge ni numéro de programme ; à revoir si le commit de BIMCraft change. `wasm-opt` ne reçoit que les fonctions que lit Safari 16.4 : avec toutes, il écrit un fichier que Safari refuse. `converters/ring` remplace la caisse `ring`, dont BIMCraft n'utilise que SHA-256 et qui demande un compilateur C.

## SketchUp

`.skp` de SketchUp, lu sans SketchUp par la caisse `vendor/skp` (origine et licence dans son `README`). Groupes et composants deviennent des objets, avec le nom du groupe ou de sa balise ; ce qui est masqué dans SketchUp l'est ici. Une face peinte d'une matière opaque à moins de 75 %, ou dont la matière, le groupe ou la balise dit « vitre », « glass »…, laisse passer la lumière ; une face sans matière prend celle de son groupe, comme dans SketchUp. Pas repris : couleurs et textures, car le dessin est au trait, textes, cotes et plans de coupe.

**Limite** : un fichier de SketchUp 2019 ou 2020 dont une balise a un type de trait (pointillés) n'est pas lu ; l'enregistrer en version 2021 ou plus récente. Essayé sur les 137 fichiers d'essai d'OpenSKP : 117 lus, les autres sont vides, très anciens ou fabriqués pour échouer, et ces trois-là.

## OBJ

Faces de tout nombre de côtés, groupes et objets nommés, transparence du `.mtl` posé à côté. Un `.obj` ne dit ni son unité ni son axe vertical : un commentaire les donne parfois, sinon ils sont devinés d'après les dimensions et la direction des faces. `Taille de la maquette` corrige en un clic. Sur le web, le `.mtl` n'est pas lu : les vitrages ne sont alors reconnus que par leur nom.

## SketchCraft

`.sketchcraft`, en mètres. Mêmes règles que SketchUp.

## Reconnaître le bâtiment

Voir [GEOMETRY](GEOMETRY.md#reconnaître-un-bâtiment). La première vue montre la plus grande pièce du rez-de-chaussée, de face ; sans pièce fermée, le bâtiment entier de l'extérieur, à 45°.

## Suivre une maquette

Sur ordinateur, la maquette ouverte est surveillée : dès qu'elle est enregistrée dans BIMCraft, SketchCraft ou un autre logiciel, elle est relue et le dessin se refait, vues, cotes et retouches gardées. Un fichier à moitié écrit est ignoré jusqu'à l'enregistrement suivant ; un projet qui n'a pas changé n'est pas touché.

Ouverte en direct, elle est lue dans la fenêtre de BIMCraft ou SketchCraft, sans attendre l'enregistrement, avec ses caméras : voir [LINKS](LINKS.md).

`BIMCraft et SketchCraft` liste les maquettes ouvertes dernièrement dans ces deux logiciels, d'après la liste qu'ils tiennent eux-mêmes. PERSPECTIVA lit ces fichiers et n'y écrit jamais.

Un navigateur ne laisse pas surveiller un fichier : sur le web, `Projet → Mettre à jour la maquette`.
