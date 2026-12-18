# La publication des sorties

Les commandes `therion-update` et `check-pr` compilent des projets et publient ou contrôlent leurs
sorties. La spécification est `docs/specs/spec-publication.md` (règles `P-nn`). Le guide
utilisateur est [`thkit therion-update` et `thkit check-pr`](../user/publish.md).

## Les modules

| Module | Rôle | Règles |
|---|---|---|
| `thkit-visit::compile` | compile un projet dans une copie propre, ajoute le modèle `.3d`, liste les fichiers écrits | P-04 à P-09 |
| `thkit-visit::model` | lit l'en-tête d'un modèle `.3d` : version, titre, système de coordonnées | P-10c |
| `thkit-ngkarst::documents` | dépôt multipart, lecture d'un dossier, suppression d'un document | P-13, P-15 |
| `thkit-cli::publish::outputs` | décide du sort de chaque sortie : type, journal, plafond, ordre, relief | P-10 à P-12 |
| `thkit-cli::publish::engine` | passage de `therion-update` : projets touchés, dépôt puis suppression, commit publié, journal | P-01 à P-20, P-29 à P-31 |
| `thkit-cli::publish::check` | passage de `check-pr` : compilation, `.xvi` périmés, avertissements, rapport | P-21 à P-26 |
| `thkit-cli::publish::comment` | commentaire unique, réécrit à chaque passage | P-16, P-25 |

Le moteur ne connaît ni Therion ni le réseau. Il reçoit trois traits : `Forge` (l'issue et les
commentaires), `Store` (ngkarst) et `Build` (la compilation). Les tests de `engine` et de `check`
les remplacent par des doublures en mémoire, définies dans `publish/testing.rs`.

```mermaid
flowchart LR
    engine["publish::engine<br>publish::check"]
    engine --> forgeTrait["trait Forge"]
    engine --> store["trait Store"]
    engine --> build["trait Build"]
    forgeTrait --> gitea["thkit_forge::Gitea"]
    store --> client["thkit_ngkarst::Client"]
    build --> therion["TherionBuild<br>thkit-visit::compile"]
    forgeTrait -. "tests" .-> doubles["publish/testing.rs<br>doublures en mémoire"]
    store -. "tests" .-> doubles
    build -. "tests" .-> doubles
```

## Points à garder

- La colonne « Last run » de l'issue de suivi appartient à `link-update` (règle L-23) :
  `therion-update` ne l'écrit jamais. Il avance seulement le dernier commit publié, par
  `tracking::sync_with`. Il y passe toutes les lignes de la table avec leur état, celles des
  projets disparus de Git comprises : `merge` marque `absent` toute ligne que la liste ne porte
  pas, et ce travail revient à `link-update`.
- `outputs::plan` est une fonction pure : le nombre d'avertissements lui est donné. `inspect` lit
  le journal et le modèle, puis appelle `plan`. Le moteur et `check` passent par `inspect`.
- Le journal déposé (`Deposit::journal`) ne compte pas dans les dépôts : un passage qui ne dépose
  que lui échoue avec `nothing to deposit` (règle P-13).
- Therion écrit le système de coordonnées du modèle en minuscules (`epsg:32631`). ngkarst accepte
  les deux casses (`packages/shared/src/relief.ts` de CDS74/ngkarst) : `has_relief_cs` aussi.
  Les tests `the_model_*` de `thkit-visit/tests/therion.rs` le vérifient avec Therion.
- Le journal et le commentaire partagent la ligne d'un projet : `Outcome::success` l'écrit une fois.
  Un détail qui ne va que dans le journal passe par `Outcome::details` (règle P-31).
- Le dépôt précède la suppression (règle P-13). Ne jamais inverser l'ordre : un dossier ne reste
  jamais vide après un échec.
- Une écriture sur ngkarst ne se rejoue pas après une erreur de transport. Le code 429 fait
  exception : ngkarst refuse l'appel avant d'agir.
- `Compiled` efface la copie quand la valeur disparaît. Garder la valeur tant qu'on lit les
  sorties : `Built::_guard` le fait.
- Deux compilations d'un même projet donnent des `.xvi` identiques à l'octet près (vérifié avec
  Therion 6.4.1 sur l'exemple `basics`). Les `.3d` et les PDF changent : ne jamais les comparer.

## Essais locaux

La tâche `cargo xtask compile-check` compile tous les projets d'un dépôt, avec l'image locale, et
liste ceux qui ne compilent pas. Elle n'a besoin ni de la forge ni de ngkarst. Le chapitre
[Tests d'intégration locaux](integration.md) donne la procédure contre une preview de ngkarst.
