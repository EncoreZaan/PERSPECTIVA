# Avancement

État au 31 décembre 2026 : version 0.7.1, pour Windows, Mac, Linux et iPad. Ce document suffit pour reprendre le projet sans l'historique des discussions. À mettre à jour à chaque chantier fini.

## En une phrase

PERSPECTIVA transforme une maquette d'architecture en dessin de perspective exact avec sa vraie construction, pour l'architecture intérieure. Tout est en Rust, sur ordinateur et dans le navigateur (iPad), et toutes les IA peuvent s'en servir par MCP.

## Où trouver quoi

| Quoi | Où |
| --- | --- |
| Règles à suivre avant toute modification | [AGENTS.md](../AGENTS.md) |
| Version web et iPad, publiée à chaque `push` sur `main` | https://encorezaan.github.io/PERSPECTIVA/ |
| Windows, publié depuis l'ordinateur ; Mac, Linux et iPad, ajoutés par GitHub à chaque étiquette `v…` | https://github.com/EncoreZaan/PERSPECTIVA/releases/latest |
| Caisses et décisions | [ARCHITECTURE](ARCHITECTURE.md) |
| Lien avec BIMCraft et SketchCraft | [LINKS](LINKS.md) |
| Sur un iPad : application, gestes, dessin d'un ordinateur | [IPAD](IPAD.md) |
| Outils pour les IA | [MCP](MCP.md) |
| Format des projets, `SCHEMA` 6 | [FILE_FORMAT](FILE_FORMAT.md) |

## Fait

| Chantier | Contenu |
| --- | --- |
| Moteur | perspectives à 1, 2 et 3 points, parties cachées, ombres, cercles, 42 calques de construction, chaque objet construit à part |
| Maquettes | BIMCraft, SketchUp, SketchCraft, OBJ, GLB, IFC et Revit ; ces deux-là par BIMCraft installé sur ordinateur, par son moteur sur le web et l'iPad |
| Caméras | placées sur le plan comme dans Revit, de face, à 45° ou libres, hauteur d'œil réglable, vues multiples |
| Par-dessus le dessin | cotes, textes, crayon, ligne, cercle, gomme |
| Sorties | PDF, SVG, DXF, PNG à l'échelle, une vue ou toutes |
| IA | 66 outils MCP, seuls ou dans la fenêtre ouverte (port 7979) |
| Diffusion | web hors ligne, installateur Windows, vérifications automatiques à chaque `push` |
| 0.3.0 : BIMCraft et SketchCraft | extensions officielles dans les deux, projet ouvert suivi en direct, caméras devenues vues, dessin posé sur une feuille |
| 0.4.0 : à la demande | PERSPECTIVA s'ouvre quand un bouton de BIMCraft ou SketchCraft le demande ; feuilles gardées à jour. Deux cases à cocher |

### 0.7.1 : 45G et 45D

Demande : « il y a deux points de fuite 45G et 45D […] il te manque des points de fuite ». C'est la méthode de ses planches : PF au centre de l'horizon, 45G à gauche, 45D à droite ([CONSTRUCTION](CONSTRUCTION.md), « Carrés et diagonales »).

| Chantier | Contenu | Essayé |
| --- | --- | --- |
| 45G, 45D et PF | points de fuite, à tous les niveaux, de face et à 45° ; ils remplacent D1 et D2 dans ces vues, et Dc1 et Dc2 partout | positions refaites par la focale dans les essais ; pièce modèle à 1, 2 et 3 points regardée |
| Vrais carrés | leurs diagonales vont donc à ces points ; avant, les cases étaient des rectangles ajustés à la pièce | profondeurs retrouvées à la règle |
| Points hors de la feuille | flèche, nom et distance au cadre sur la feuille ; flèche et nom au bord de la fenêtre | distance recalculée à part ; regardé sur la feuille et dans la fenêtre |

Une fois, l'essai `perspectiva-ui --lib` a tout réussi puis est tombé en se fermant (0xc0000409), pendant que l'ordinateur était très occupé. Pas revu en huit passages : à surveiller, sans doute un pilote graphique.

### 0.7.0 : tous les traits, comme sur une planche à la main

Demande : « voir absolument tous les traits de construction », « pouvoir changer leurs opacités », et un dessin comme les croquis d'école fournis en exemple (plan en carrés dans le coin, observateur, objets nommés, HSP, hauteurs, fuyantes sur toute la feuille). Méthode : [CONSTRUCTION](CONSTRUCTION.md).

| Chantier | Contenu | Essayé |
| --- | --- | --- |
| « Tous les traits » | un bouton au-dessus du dessin montre les 42 calques, croquis et plan compris, et cadre le tout ; touché de nouveau, il rend les réglages d'avant | dans la fenêtre ; dessin et feuille contrôlés par un essai |
| Opacités | deux curseurs au-dessus du dessin (construction 0 à 200 %, dessin fini), un par groupe, un par calque | dans la fenêtre ; calcul contrôlé par un essai |
| Croquis de plan | `sketch.rs` : plan coté en carrés, observateur et flèche, objets nommés, HSP, mur d'en face ou façade ; case oui ou non | mesuré à la règle dans les essais ; pièce modèle à 1, 2 et 3 points de fuite, cube, maison dedans et dehors, regardés |
| Carrés et diagonales | `squares.rs` : sol, murs, plafond ; côté automatique ou choisi | profondeurs retrouvées à la règle dans les essais |
| Horizon et ligne de terre | d'un bord à l'autre de la feuille, LT graduée partout | essai de mise en page, images regardées |
| « Pas à pas », planches, guide | commencent par le croquis, une étape pour les carrés | dans la fenêtre et sur les planches |
| IA | `set_construction` : `everything`, `sketch`, `side`, `group_strengths` | essai du protocole |

Vitesse inchangée : 1 200 objets, 50 à 60 ms ; 5 300 objets, 210 à 245 ms, tous traits et soleil. Version publiée par GitHub installée sur un PC Windows : le programme pour les IA y répond en 0.7.0 et montre tous les traits ; la fenêtre installée n'a pas été regardée. **Pas essayé** : sur un vrai iPad, ni une planche imprimée.

À savoir : dans un dessin complet de maison, quelques fuyantes d'objets inclinés vont jusqu'au bord de la feuille : leur point de fuite est au-delà.

### 0.6.0 : la puissance

Mesuré sur un ordinateur à 20 cœurs logiques et puce graphique intégrée (Radeon 880M), avec tous les traits et le soleil, sur deux villes d'essai de 1 200 et 5 300 objets. Le détail des règles est dans [ARCHITECTURE](ARCHITECTURE.md), « Vitesse ».

| Chantier | Avant → après (1 200 objets) | (5 300 objets) | Essayé |
| --- | --- | --- | --- |
| Calcul sur tous les cœurs, ombres surtout | 413 → 50 ms | 1 950 → 227 ms | dessins, étapes et points de vue comparés à ceux d'avant, au bit près, à 1, 2 et 3 points de fuite, sans lumière, au soleil et à la lampe |
| Sur un seul cœur (navigateur) | | 1 832 → 1 295 ms | mesuré sur ordinateur, limité à un cœur ; pas sur un iPad |
| Traits gardés par la carte graphique | une image : 41 → 14 ms | 151 → 23 ms | image comparée à celle d'egui, au pixel, avec DirectX 12, Vulkan et OpenGL |
| La fenêtre ne se fige plus | attend le dessin 10 ms au plus, puis le montre quand il est prêt | de même ; elle restait figée près de 2 s | essais d'interface, dont un document changé plus vite que dessiné |
| Ouvrir une maquette GLB | 107 → 36 ms | 866 → 219 ms | mesuré ; dessins identiques ensuite |
| Exports PDF, planches | | 347 → 167 ms, 634 → 457 ms | mesurés |

Essayé aussi : une vraie fenêtre Windows avec 5 300 objets, qui répond en moins d'une milliseconde ; le site dans Edge, sur la vraie puce, 129 images par seconde en zoomant sur ces 5 300 objets au niveau « Intermédiaire » ; le site dans WebKit, dessin juste (ce navigateur d'essai n'a pas de puce graphique : sa vitesse ne dit rien d'un iPad) ; l'iPad simulé par GitHub, traits dessinés par Metal, feuille déplacée au trackpad. **Pas essayé** : la vitesse sur un vrai iPad.

### 0.5.0

| Chantier | Contenu | Essayé |
| --- | --- | --- |
| Objets qui se traversent | leur ligne d'intersection est calculée et dessinée ([GEOMETRY](GEOMETRY.md)) | 200 paires au hasard contre un autre calcul ; deux vraies maquettes regardées avant et après ; 0 à 10 ms de plus par image, 160 ms sur une tour de 9 500 objets |
| Grands dessins | 13 000 traits dans BIMCraft, 40 000 dans SketchCraft, traits réunis bout à bout ([LINKS](LINKS.md)) | dessin complet d'une maquette de 949 objets dans une vraie fenêtre BIMCraft, 16 s, remplacé en 15 s ; 384 objets dans SketchCraft, 0,7 s |
| Verre de SketchUp | reconnu par la transparence ou le nom de sa matière ([IMPORT_PIPELINE](IMPORT_PIPELINE.md)) | deux fichiers écrits par le moteur de SketchUp, 2017 et 2021 ; 117 fichiers d'essai sur 137 lus, une villa de 1 006 objets |
| Montrer sur un iPad | l'ordinateur donne la page et le projet sur le Wi-Fi, avec un code ; l'iPad suit en direct ([IPAD](IPAD.md)) | par l'adresse du Wi-Fi, avec WebKit, le moteur de Safari, réglé comme un iPad Pro : affichage, changement reçu, vues gardées une fois touché, retour, coupure. **Pas sur un vrai iPad** |
| Construction de chaque objet | mise en place mesurée, empreinte au sol, hauteurs reportées, boîte, diagonales, fuyantes de toutes les arêtes ; tous les objets ou un seul ([CONSTRUCTION](CONSTRUCTION.md)) | la construction refaite à la règle dans les essais ; images de la pièce modèle, d'une maison et d'une villa de 1 006 objets, 28 000 traits en 40 ms |
| Plan sur le dessin | case « Plan de construction sur le dessin », oui ou non, pour toutes les vues, à l'écran et à l'export ; même quand le regard est penché ([CONSTRUCTION](CONSTRUCTION.md)) | rayons refaits à la règle dans les essais, à 2 et 3 points de fuite ; regardé dans la fenêtre et sur la feuille |
| Construction pas à pas | bouton « Pas à pas » : chaque étape et chaque objet se tracent dans l'ordre, avec les longueurs à porter. « Exporter », « Planches de construction (PDF) », d'une vue ou de toutes | tous les traits du dessin retrouvés dans les étapes ; planches regardées pour la pièce modèle, une maison et une villa de 1 006 objets (49 pages, 0,2 s) ; dans la fenêtre, avec une image par moments clés |
| Exercices et points de vue proposés | « Exporter », « Exercice avec corrigé (PDF) » : horizon et points de fuite, mesures, mise en place d'un objet. « Proposer des points de vue » dans « Vue » ([CONSTRUCTION](CONSTRUCTION.md)) | énoncé et corrigé à la même échelle, objet absent de l'énoncé, réponses comparées aux dimensions ; vues recomptées à part ; regardés dans la fenêtre et en images. Pas donnés à de vrais élèves |
| Coupes libres | bouton « Couper » du plan, ou « Coupes » dans les réglages : le long d'une ligne ou à une hauteur ; murs coupés pleins ([GEOMETRY](GEOMETRY.md)) | 60 coupes au hasard contre un autre calcul ; dans la fenêtre, sur une maison |
| Application iPad | la même que sur ordinateur, tous les cœurs et Metal, avec le moteur de BIMCraft ; `.ipa` à signer soi-même ([IPAD](IPAD.md)) | sur un iPad Pro 13 pouces simulé par GitHub : dessin, maquette reçue d'une autre application, projet retrouvé au redémarrage, boutons touchés, trait au doigt, texte au clavier validé par « Entrée », projet enregistré dans Fichiers, passage du portrait au paysage. Avec le moteur : une maison BIMCraft et la même en IFC ouvertes, 33 objets (workflow « iPad », case « essai_moteur », une heure). **Pas sur un vrai iPad**, ni un gros Revit |
| Doigts et Apple Pencil | `hands.rs`, avant egui : paume ignorée, deux doigts déplacent, toucher à deux doigts annule, panneaux qui défilent même depuis un curseur, trait qui suit la pression, boutons à la taille du doigt, portrait, paysage, écran partagé | contacts simulés un par un dans la vraie interface, images regardées en six formats ; stylet simulé sur le site, avec WebKit. **Pas avec un vrai Pencil** |
| Magic Keyboard et trackpad | touches, raccourcis, survol, clic, défilement avec élan, pincement, copier-coller ; `desk.rs` de l'application iPad, car `winit` ne les transmet pas ([IPAD](IPAD.md)). Survol du Pencil par la même occasion | sur l'iPad simulé : flèches dans un texte, ⌘Z, ⇧⌘Z, ⌘S, Échap ; pointeur d'Apple qui survole, clique, dessine, fait glisser la feuille et défiler les réglages. Dans l'interface : feuille déplacée du même nombre de points que les doigts, zoom autour du pointeur. Sur le site, avec WebKit. **Pas essayés** : le pincement du trackpad et le survol du Pencil dans l'application, un clavier AZERTY, un vrai Magic Keyboard |
| Nombres à la française | une virgule est acceptée partout ; elle était ignorée | dans la fenêtre |
| IFC et Revit dans le navigateur | convertisseur web refait par GitHub ([IMPORT_PIPELINE](IMPORT_PIPELINE.md)) | avec WebKit : maison en BIMCraft et IFC, villa de 949 objets en 3,7 s ; deux Revit de 144 et 183 Mo arrêtent la page, refusés désormais avec un message |
| Mac et Linux | l'application se fabrique sur GitHub avec celle de Windows, à chaque étiquette `v…` | ouverte sur un Mac et un Linux de GitHub, fenêtre photographiée. Sur Mac elle n'est pas signée : au premier lancement, macOS la refuse, il faut l'autoriser dans Réglages, Confidentialité et sécurité, « Ouvrir quand même » |
| Textes inclinés | tracés en lettres dans SketchCraft | deux cotes inclinées dans SketchCraft, regardées |

**Essayé pour la 0.4.0**, sur Windows : demande écrite dans un modèle par le moteur de SketchCraft, puis dans une vraie fenêtre BIMCraft ; PERSPECTIVA s'ouvre et pose le dessin en 2 à 3 secondes ; caméra déplacée dans BIMCraft ou SketchCraft, feuille refaite seule 12 à 13 secondes après. **Pas essayé** : le redémarrage de Windows, le relais du veilleur à une nouvelle version pendant une installation.

**Essayé pour la 0.3.0** : tous les essais automatiques, sur Linux et Windows ; le programme d'installation publié ; le lien avec de vraies fenêtres de BIMCraft 0.12.0, et avec SketchCraft (moteur 0.3.30, boutons vus dans la fenêtre 0.3.28), sur des maquettes d'exemple. **Pas essayé** : cliquer les boutons à la souris dans une fenêtre SketchCraft (leur code a tourné hors fenêtre, avec le vrai moteur).

**Choix du lien** : les logiciels restent séparés, reliés par des extensions officielles et un lien direct. Modifier BIMCraft ou SketchCraft aurait demandé d'en entretenir une copie, dépassée à chacune de leurs mises à jour.

## Reste à faire

Rien n'est bloquant. Dans l'ordre d'utilité :

1. **Essayer sur un vrai iPad, avec le Pencil** : jamais fait. Vérifier l'installation, la vitesse, la paume, la pression, le survol, le Magic Keyboard en AZERTY, le trackpad, un gros IFC, l'export PDF.
2. **Décider du compte Apple** : gratuit, l'application est à signer de nouveau tous les 7 jours ; développeur (99 € par an), un an, ou TestFlight et l'App Store.
3. **Imprimer un PDF et le mesurer** à la règle : l'échelle est vérifiée par calcul, pas sur papier.
4. **Choisir la licence du dépôt.** Il est public sans licence : personne n'a le droit de réutiliser le code.
5. **Relier les IA voulues** au MCP : `perspectiva-mcp config` donne le réglage de chacune, rien n'est écrit tout seul.
6. Signer le programme d'installation (certificat payant) pour supprimer l'avertissement de Windows.
7. Proposer les extensions aux catalogues de BIMCraft et SketchCraft : à décider, rien n'a été envoyé.

## Limites connues

- Les boutons n'ouvrent PERSPECTIVA que si la case est cochée, sur Windows. Une fenêtre ouverte sur un autre projet ne leur répond pas.
- Le suivi en direct demande un ordinateur ; un iPad suit cet ordinateur ([IPAD](IPAD.md)), ou lit le fichier et ses caméras.
- Une feuille gardée à jour est refaite une fois à chaque ouverture du projet, même sans changement.
- Les autres limites du lien sont dans [LINKS](LINKS.md), celles du projet dans le [README](../README.md).

## Lever les limites

Pistes étudiées le 30 décembre 2026. Reste, dans l'ordre conseillé :

| Limite | Comment la lever | Dépend de nous |
| --- | --- | --- |
| Navigateur sur un seul cœur | un serveur qui envoie les en-têtes COOP et COEP, ce que GitHub Pages ne fait pas, et une version de Rust non stable. L'application n'a pas cette limite | en partie |
| Meubles de Revit en boîtes | BIMCraft doit lire la géométrie des familles ; en attendant, exporter en IFC | non |
| Revit de plus de 100 Mo dans un navigateur | mémoire du navigateur : l'application, ou l'IFC | non |
| Pencil : double-toucher, pincement | à demander au système dans `desk.rs`, comme le reste | oui |
| Cadrage décalé absent des caméras | BIMCraft et SketchCraft doivent l'ajouter ; le dessin posé sur la feuille est déjà juste | non, à leur proposer |
| Avertissement de Windows à l'installation | signature : certificat payant, ou service gratuit pour logiciels libres une fois la licence choisie | non, décision et compte |

## Pour reprendre

Les commandes à passer avant de rendre un travail sont dans [AGENTS.md](../AGENTS.md).

**Publier une version** : changer `version` dans `Cargo.toml`, `integrations/bimcraft/Cargo.toml`, `apps/perspectiva-ipad/Cargo.toml` et les deux `integrations/*/plugin.json` (un essai vérifie qu'ils sont d'accord), `cargo update --workspace --offline` dans ces trois dossiers, refaire le module par `sh integrations/bimcraft/build.sh`, écrire `docs/versions/X.Y.Z.md`, passer les commandes d'AGENTS.md sur l'ordinateur, puis :

1. `sh apps/perspectiva-setup/publier.sh` : fabrique tout ce qui est Windows sur l'ordinateur et l'installe. 3 minutes, 7 la première fois. C'est la version à essayer.
2. enregistrer et envoyer `main`.
3. `sh apps/perspectiva-setup/publier.sh --envoyer` : le même, puis pose l'étiquette et publie les programmes Windows.

GitHub ajoute seul Mac, Linux et iPad, environ 40 minutes après ; la version devient alors « la dernière ». Essayé de bout en bout avec la 0.7.1. Le Mac et l'iPad demandent les outils d'Apple, qui n'existent que sur Mac. **Ne pas attendre GitHub pour installer ni pour rendre le travail** : c'est la demande de l'auteur.

**Pièges déjà rencontrés**

- Les essais d'interface tournent exprès sur un moteur graphique logiciel : leurs temps d'affichage ne disent rien d'une vraie carte. Pour mesurer, choisir l'adaptateur par `WgpuTestRenderer::from_setup`.
- Un calcul partagé doit rendre ses résultats dans l'ordre des entrées : passer par `spread` et `gather`, jamais par une liste commune.
- Dans les essais d'interface, `App::waiting()` fait attendre le dessin ; sans lui, la fenêtre peut encore montrer l'ancien.
- Ce qui change l'aspect des traits doit entrer dans `Look` (`ui/src/strokes.rs`), sinon la carte graphique garde les anciens.
- Exporter plusieurs PNG en même temps prendrait des gigaoctets : ils passent l'un après l'autre.
- Essayer le lien sans toucher aux vrais réglages : `BIMCRAFT_FAVORITES`, `BIMCRAFT_PLUGINS` et `SKETCHCRAFT_DOC` désignent un dossier à part. Travailler sur des copies, jamais sur de vrais projets, et n'en publier aucun.
- `APPDATA` déplace les réglages de PERSPECTIVA (`sheets.json`, verrous), sauf `data/app.ron`, qu'egui demande à Windows : fermer la fenêtre d'essai avant qu'elle n'enregistre.
- L'essai du veilleur écrit une vraie valeur `PERSPECTIVA` dans `HKCU\…\Run` : la retirer à la fin.
- BIMCraft refuse un trait dont deux points de suite sont les mêmes : l'arrondi au millième de millimètre en crée, ils sont retirés après lui.
- La limite de 5 000 traits de SketchCraft vaut pour une commande, pas pour une feuille.
- Le convertisseur web de BIMCraft se fait par un workflow à lancer à la main ([IMPORT_PIPELINE](IMPORT_PIPELINE.md)).
- `cargo test` lancé dans `apps/perspectiva-ipad` ou `converters/bimc` compile le moteur : 17 Go de mémoire. Pour l'iPad, `--no-default-features`.
- Une cible iOS dans le `deny.toml` principal y fait entrer des caisses MPL qui n'y sont pas : l'iPad a le sien.
- Dans une fenêtre, un contact passe par `hands.rs` : lire `hands::ask` et `hands::pinch`, pas `multi_touch()` d'egui.
- Le simulateur d'iPad ne dit pas ce qui est écrit sur les boutons : `touch.py` les touche par leur place.
- La touche « Entrée » du clavier de l'iPad arrive à `winit` comme un caractère, qu'egui jette : `Keys`, dans `apps/perspectiva-ipad`, la renomme avant.
- Dans `desk.rs`, un défilement peut tenir tout entier dans son message de début, et egui ne bouge rien à ce message-là. Un pointeur qui survole est annoncé comme un contact : le refuser fait taire le survol.
- Le croquis est en millimètres d'image et ses textes grandissent avec la feuille (`Mark::height_at`), à la différence des autres noms.
- Deux textes dans la fenêtre ne doivent pas porter le même nom qu'un onglet : les essais d'interface cherchent par nom.
- Une nouvelle option de feuille ou de croquis doit entrer dans `draws_like` (`document.rs`), sinon la fenêtre garde l'ancien dessin.
- GitHub prend le dernier Rust stable, dont clippy peut refuser ce que celui de l'ordinateur accepte. Comparer `rustc --version` avec la version affichée par GitHub avant de publier.
- Un seul appareil graphique à la fois dans les essais d'interface, sinon le pilote DirectX 12 de certaines machines tombe.
- Le port 7878 est souvent pris par un autre logiciel : PERSPECTIVA utilise 7979.
- `ipad.zip` doit être à côté du programme : la publication le fait ; pour un essai, donner le sien par `PERSPECTIVA_IPAD`.
- Un nombre d'essais passe par `playwright` en Python, avec WebKit : c'est ce qui ressemble le plus à un iPad sans en avoir un.
- `gh api` abîme les fichiers binaires : prendre `raw.githubusercontent.com`.
- Un programme compilé ici garde des chemins de l'ordinateur, sauf par `publier.sh`, qui les retire et refuse de continuer s'il en reste. Ne rien publier d'autre.
