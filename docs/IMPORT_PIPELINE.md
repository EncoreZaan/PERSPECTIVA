# Import de maquettes

**État : pas encore réalisé.** Ce document fixe la conception ; seule la conversion d'axes et d'unités (`source_to_world`) existe et est testée.

```mermaid
graph LR
  F[Fichier] --> A[Adaptateur du format] --> N[Maillages normalisés] --> C[Contrôles] --> S[Scene]
```

1. **Adaptateur** : lit un format, rien d'autre. Aucune projection.
2. **Normalisation** : mètres, Z vers le haut, sommets soudés, faces orientées, nom et catégorie gardés.
3. **Contrôles** : triangles dégénérés retirés, valeurs non finies refusées, taille annoncée si elle paraît absurde (erreur d'unité probable).
4. **Scène** : le volume de référence (murs dominants) fixe les axes, donc les points de fuite.

## Ordre

| Format | Moyen | Remarque |
| --- | --- | --- |
| GLB | caisse `gltf` | premier : BIMCraft l'exporte avec nom, GUID et catégorie de chaque élément |
| OBJ | lecteur OBJ | géométrie seule |
| IFC | par BIMCraft, qui le convertit en GLB | éviter de réécrire un moteur IFC |
| SKP | par `sketcraft-skp` | lecteur en Rust pur, à isoler derrière une option |

À prévoir avec l'import : un index spatial pour les parties cachées, et une limite de mémoire sur iPad.
