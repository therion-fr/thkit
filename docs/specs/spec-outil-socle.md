# Spécification du socle de l'outil

Ticket #2, lot B2 du ticket chapeau CDS74/ngkarst#709. Ce document fixe ce que les commandes de
l'outil (#3, #4) partagent : la lecture d'un projet Therion, le fichier de configuration du dépôt de
topographies, les variables d'environnement, l'issue de suivi et les codes de sortie. Chaque
exigence porte un identifiant stable `S-nn`.

Vocabulaire :

- **dépôt** : le dépôt Git de topographies que l'outil lit ;
- **répertoire** : un dossier de ce dépôt ;
- **projet** : un `thconfig` et tous les fichiers qu'il charge ;
- **issue de suivi** : l'issue permanente du dépôt qui porte la table des liens.

## Lecture d'un projet Therion

La lecture suit Therion 6.4.1 (`thinput.cxx`, `thconfig.cxx`, `thdatareader.cxx`, `thparse.cxx`).
Les règles ci-dessous en reprennent le comportement ; une différence avec Therion est une anomalie.

### Lignes

- **S-01** Un fichier se découpe en lignes au caractère `\n`. Therion retire en fin de ligne les
  octets inférieurs à 33 et, sur x86-64 où le type `char` est signé, les octets supérieurs ou
  égaux à 128. Le lecteur fait de même.
- **S-02** Une ligne qui finit par `\` se joint à la suivante, sans le `\`. Une ligne vide hors de
  ces jonctions est sautée.
- **S-03** Le premier mot d'une ligne est la commande. Si la commande commence par `#`, la ligne
  est un commentaire.
- **S-04** Les arguments se découpent selon `thsplit_args` : un argument entre guillemets peut
  contenir des espaces (`""` vaut un guillemet), un argument entre crochets aussi (les crochets
  s'imbriquent). Un `#` au début d'un argument ouvre un commentaire jusqu'à la fin de la ligne.
- **S-05** La commande `encoding <nom>` fixe l'encodage des lignes suivantes du même fichier.
  L'encodage par défaut est UTF-8. Un nom inconnu est signalé, et le fichier reste en UTF-8.

### Fichier `thconfig`

- **S-06** Hors bloc, `input <fichier>` charge un autre fichier de configuration. Le chemin se
  résout par rapport au répertoire du fichier qui contient la commande, sans extension ajoutée.
- **S-07** `source <fichier>` déclare un fichier de données. Le répertoire du fichier qui contient
  la commande rejoint le chemin de recherche du projet.
- **S-08** `source` sans argument ouvre un bloc de données jusqu'à `endsource`. Dans ce bloc,
  `input` et `import` se lisent comme dans un fichier de données (S-12), par rapport au fichier
  de configuration.
- **S-09** `layout`, `lookup` et `comment` ouvrent un bloc jusqu'à `endlayout`, `endlookup` et
  `endcomment`. Dans ces blocs, Therion n'interprète ni `input` ni `encoding`, et une ligne dont
  le premier caractère visible est `#` est un commentaire.
- **S-10** `export <type> …` déclare une sortie (S-14).

### Fichiers de données

- **S-11** Un fichier de données déclaré par `source` se cherche d'abord dans le répertoire du
  `thconfig`, puis dans chaque répertoire du chemin de recherche. Dans chaque répertoire, le lecteur
  essaie le nom tel quel, puis avec `.th`, puis avec `.th2`. L'outil lance Therion dans le
  répertoire du `thconfig` : ce répertoire est celui de Therion.
- **S-12** Dans un fichier de données, `input <fichier>` se cherche d'abord dans le répertoire du
  fichier qui contient la commande, puis dans le chemin de recherche, avec les mêmes extensions.
  `import <fichier>` (un fichier Survex `.3d`, par exemple) se résout par rapport au répertoire du
  fichier qui contient la commande, sans extension ajoutée ni chemin de recherche.
- **S-12b** Therion lit `therion.ini` dans son répertoire de travail, avant la configuration. Si
  ce fichier existe dans le répertoire du `thconfig`, il fait partie du projet.
- **S-13** Une inclusion introuvable est notée avec le fichier, la ligne et les chemins essayés ;
  la lecture continue. Une inclusion récursive est signalée et n'est pas suivie.

### Sorties

- **S-14** Un `export` donne :

  | Champ | Valeur |
  |---|---|
  | nature | `map`, `atlas`, `model`, `database`, `survey-list`, `cave-list` ou `continuation-list` |
  | format | option `-fmt` ou `-format` ; sinon, l'extension de la sortie ; sinon, le format par défaut |
  | projection | option `-proj` ou `-projection` de `map` et `atlas` ; `plan` par défaut |
  | sortie | option `-o` ou `-output`, par rapport au répertoire du `thconfig` ; sinon, le nom par défaut |

- **S-15** Formats et noms par défaut, repris de Therion :

  | Nature | Format par défaut | Extensions reconnues | Nom par défaut |
  |---|---|---|---|
  | `map` | `pdf` | `.pdf`, `.svg`, `.xhtml`, `.xvi` | `cave.<format>` |
  | `atlas` | `pdf` | `.pdf` | `cave.pdf` |
  | `model` | `loch` | `.plt`, `.3d`, `.wrl`, `.vrml`, `.3dmf` | `cave.lox`, `cave.3d`… selon le format |
  | `survey-list`, `cave-list`, `continuation-list` | `html` | `.txt`, `.html`, `.htm` | `table.html`… |
  | `database` | aucun | `.sql`, `.csv` | `cave.sql` ou `cave.csv` |

### Projets d'un dépôt

- **S-16** Un fichier est candidat si son nom commence par `thconfig` (`thconfig`, `thconfig.1`,
  `thconfigpdc`) ou finit par `.thconfig`, `.thcfg` ou `.thc`. Un fichier sans extension de moins
  de 1 Mio est aussi candidat s'il contient une commande `source` (`Moussiere`). Une copie de
  sauvegarde n'est pas candidate : son nom finit par `.old`, `.bak`, `.orig`, `~`, ` copy`,
  ` - Copie` ou ` - Copy`, ou commence par `Copie de ` ou `Copy of `. Le dossier `.git` et les
  répertoires écartés par la configuration (S-19) ne sont pas parcourus. Un lien symbolique vers
  un fichier compte comme ce fichier ; un lien vers un répertoire n'est pas suivi.
- **S-17** Un candidat chargé par `input` depuis un autre candidat est un fragment (une mise en
  page commune, par exemple) : il n'est pas un projet. Un candidat qui ne déclare aucune
  `source` est aussi un fragment.
- **S-18** Le graphe inverse associe à chaque fichier les projets qui le chargent. Un chemin essayé
  pour une inclusion introuvable y figure aussi : créer ce fichier change le projet. Il en va de
  même pour un chemin essayé avant une inclusion trouvée, et pour `therion.ini` dans le
  répertoire du `thconfig`. Un chemin relatif se lit par rapport à
  la racine du dépôt.

## Configuration et environnement

- **S-19** Le fichier `.thkit.toml`, à la racine du dépôt, est facultatif :

  ```toml
  [ngkarst]
  # Adresse de l'instance, avec le sous-domaine de l'organisation.
  url = "https://scasse.ngkarst.example"

  [scan]
  # Répertoires à écarter, par rapport à la racine du dépôt.
  exclude = ["archives", "travail/clones"]

  [tracking]
  # Langue de l'issue de suivi que l'outil ouvre : « fr » (défaut) ou « en ».
  language = "fr"
  ```

- **S-20** Une clé inconnue arrête l'outil avec un message qui la nomme.
- **S-21** Variables d'environnement :

  | Variable | Rôle |
  |---|---|
  | `NGKARST_URL` | adresse de l'instance ; elle prime sur `ngkarst.url` |
  | `NGKARST_TRUSTED_HOSTS` | hôtes `https` acceptés pour `ngkarst.url`, séparés par des virgules |
  | `NGKARST_TOKEN` | jeton d'API `ngk_…` ; jamais écrit dans un journal ni un message |
  | `GITHUB_SERVER_URL` | adresse de la forge, posée par Gitea Actions |
  | `GITHUB_REPOSITORY` | dépôt `propriétaire/nom`, posé par Gitea Actions |
  | `GITEA_TOKEN` | jeton de la forge ; le workflow le passe depuis un secret : Gitea refuse un secret nommé `GITEA_…`, le guide l'appelle `THKIT_GITEA_TOKEN` |

  Une PR peut changer `.thkit.toml`, qui est versionné. L'outil n'accepte donc l'adresse de
  `ngkarst.url` en `https` si son hôte figure dans `NGKARST_TRUSTED_HOSTS`, ou en `http` sur la
  boucle locale (`localhost`, `127.0.0.0/8`, `::1`) : sinon il s'arrête avant d'envoyer le jeton.
  `https` seul ne suffit pas : une PR peut écrire l'adresse d'un hôte qu'elle contrôle.
  L'adresse de `NGKARST_URL` n'a pas cette limite.

## Client ngkarst

- **S-22** Le client appelle `GET /api/v1/cavites` et `GET /api/v1/entrees` avec
  `Authorization: Bearer <jeton>`, page par page (`page`, `taille=500`), jusqu'à ce que le nombre
  d'éléments reçus atteigne `total` ou jusqu'à une page vide : le serveur peut servir des pages
  plus courtes que demandé.
- **S-23** Une erreur de l'API se rend avec son statut HTTP, son `code` et son `message`. Un
  message d'erreur ne contient jamais le jeton.
- **S-24** Chaque appel a un délai de 30 s. Une erreur de transport, un statut 429, 502, 503 ou 504
  se reprend deux fois au plus, après 1 s puis 2 s.

## Client de forge

- **S-25** Le client de forge est un trait : lire, chercher, créer et réécrire une issue ; lister,
  créer et réécrire les commentaires d'une PR ; lister les fichiers changés entre deux commits.
  Seul Gitea le met en œuvre. Une liste se lit page par page, jusqu'à une page sans élément
  nouveau.
- **S-26** Les fichiers changés entre deux commits viennent de `GET …/compare/<base>...<tête>` :
  l'union des fichiers des commits, avec le dernier statut de chacun.

### Branches et pull requests

Les commandes de l'outil ne demandent que le trait de S-25. Un éditeur de dépôts de topographies
(Underock, CDS74/underock#1) demande en plus les opérations de cette section (#35). Elles vivent
dans deux traits séparés : le trait de S-25 et ses doublures de test ne changent pas.

- **S-37** Le trait des branches sait : créer une branche depuis une branche, une étiquette ou un
  commit ; lister les branches ; supprimer une branche ; lire le nom de la branche par défaut ;
  lire la protection de la branche par défaut. Une branche donne son nom, son commit de tête et
  si une règle de protection la couvre.
- **S-38** Le nom d'une branche peut contenir `/`, des espaces et des lettres accentuées. Le
  client l'encode dans le chemin de l'appel.
- **S-39** La protection de la branche par défaut donne : le nom de la règle, le nombre
  d'approbations exigées, les contrôles de statut exigés, et si le compte du jeton peut pousser
  sur la branche et y fusionner une PR. Le client la lit sur la branche
  (`GET …/branches/<nom>`) : cet appel ne demande que le droit de lire le dépôt. Sans règle, le
  client rend « aucune protection ».
- **S-40** Le trait des PR sait : créer une PR d'une branche vers une autre, avec un titre et une
  description ; lire une PR ; lister les PR ouvertes, fermées, ou toutes ; fusionner une PR ;
  lister les revues d'une PR ; lister les commentaires de code d'une revue. Les commentaires
  généraux d'une PR se lisent par le trait de S-25.
- **S-41** Une PR donne : son numéro, son titre, sa description, son adresse, son état, si elle
  est un brouillon, sa branche et son commit de tête, sa branche cible, son auteur, si elle se
  fusionne sans conflit, et son commit de fusion. L'état vaut « ouverte », « fusionnée » ou
  « fermée ». Le commit de fusion n'existe que pour une PR fusionnée.
- **S-42** La fusion reçoit : la méthode (commit de fusion, rebase, rebase puis commit de fusion,
  squash), le commit de tête attendu, et l'ordre de supprimer la branche après la fusion. Quand
  le commit de tête attendu est donné, la forge refuse la fusion si la tête a changé. Le client
  rend le refus de la forge avec son statut HTTP. Il ne force jamais une fusion.
- **S-43** Une revue donne : son identifiant, son auteur, son état, son texte, le commit relu, si
  elle est périmée, si elle est écartée, et le nombre de ses commentaires de code. L'état vaut
  « approuvée », « modifications demandées », « commentée », « en attente » ou « revue
  demandée ». Un état que le client ne connaît pas se rend « inconnu », sans erreur.
- **S-44** Un commentaire de code donne : son identifiant, son texte, son auteur, le chemin du
  fichier, la ligne, et si son fil est résolu.

## Issue de suivi

- **S-27** L'issue de suivi est l'issue ouverte, écrite par le compte du jeton `GITEA_TOKEN`, dont
  la description contient le marqueur `<!-- thkit:tracking-issue v1 -->`. Le compte se lit par `GET
  /api/v1/user`. Une issue d'un autre compte est ignorée : quiconque ouvre une issue peut copier le
  marqueur et une table valide, et `link-update` agirait avec les droits du jeton ngkarst. Sans le
  scope `read:user`, l'outil s'arrête et le dit. S'il y a plusieurs issues du compte, la plus
  ancienne l'emporte. Le jeton a les scopes `write:issue` et `read:user`, et son compte a le droit
  d'écriture sur le dépôt. L'issue a une langue, `fr` ou `en`. Le titre est
  « thkit : liens entre projets Therion et ngkarst » en français, et
  « thkit: links between Therion projects and ngkarst » en anglais.
  - L'outil choisit la langue quand il ouvre l'issue : l'option `--language` de `link-init`,
    sinon la clé `language` de `[tracking]` (S-19), sinon `fr`.
  - Une issue qui existe garde sa langue : l'outil la lit et la réécrit dans cette langue, quel
    que soit le réglage. Pour changer la langue, fermer l'issue et relancer `link-init`.
  - L'outil lit la langue au premier titre de section. Il refuse une issue qui mélange les deux
    langues.
- **S-28** Après le marqueur viennent trois sections, dans cet ordre. Exemple en anglais :

  ```markdown
  <!-- thkit:tracking-issue v1 -->
  This issue is kept by thkit. Edit the Cavity and Do not publish columns: thkit keeps these edits.
  To accept a proposal, write its cavity in the Cavity column. thkit rewrites the rest of this description.

  ## Links

  | thconfig | Cavity | Do not publish | Last run |
  |---|---|---|---|
  | `zone-5/P9/cavite.thconfig` | 0b7c2a6e-2f3d-4c1b-9a8e-5d4f3c2b1a09 | [ ] | ok |
  | `zone-7/A2/thconfig` |  | [x] | new |

  ## Proposals

  - [ ] `zone-7/A2/thconfig` → 0b7c2a6e-2f3d-4c1b-9a8e-5d4f3c2b1a09 (Gouffre A2) — same name

  ## State

  Last processed commit: `05089e17f58bd5de8fa204407989558f92404647`
  ```

  Les libellés dépendent de la langue de l'issue :

  | Élément | Anglais | Français |
  |---|---|---|
  | Sections | `## Links`, `## Proposals`, `## State` | `## Liens`, `## Propositions`, `## État` |
  | En-têtes de la table | `thconfig`, `Cavity`, `Do not publish`, `Last run` | `thconfig`, `Cavité`, `Ne pas publier`, `Dernier passage` |
  | Commit traité | `Last processed commit:` | `Dernier commit traité :` |
  | Commit publié | `Last published commit:` | `Dernier commit publié :` |
  | Aucun commit | `none` | `aucun` |

  L'introduction qui suit le marqueur est aussi traduite. Les états de la colonne du dernier
  passage (`ok`, `new`, `waiting`, `absent`, `error: …`) ne sont pas traduits : l'outil les relit.

- **S-29** Une ligne de la table a quatre cellules :
  - le chemin du `thconfig`, en span de code, relatif à la racine, avec des `/` ;
  - la cavité : vide, un uuid, ou une URL qui finit par `/cavites/<uuid>` ;
  - « ne pas publier » : vide, `[ ]`, `[x]` ou `[X]` ;
  - le dernier passage : texte libre, écrit par l'outil.
- **S-30** Une proposition est un élément de liste `- [ ]` ou `- [x]` qui commence par le chemin
  d'un `thconfig` en span de code. L'outil garde son texte tel quel.
- **S-31** La première ligne de la section d'état (`## State` ou `## État`) est obligatoire. Elle
  vaut `` Last processed commit: `<sha>` `` ou `Last processed commit: none` en anglais, et
  `` Dernier commit traité : `<sha>` `` ou `Dernier commit traité : aucun` en français. Une seconde
  ligne facultative, `` Last published commit: `<sha>` `` ou `` Dernier commit publié : `<sha>` ``,
  appartient à `therion-update` ([spec-publication.md](spec-publication.md), P-17).
- **S-32** Un format illisible arrête l'outil : le message cite le numéro et le texte de la ligne.
  Une ligne vide est permise partout ; le texte avant `## Links` est réécrit par l'outil.
- **S-33** À chaque passage, l'outil fusionne la table avec les projets trouvés :
  - un projet déjà listé garde sa cavité et sa case ; l'outil réécrit son dernier passage ;
  - un projet nouveau entre avec une cavité vide et une case vide ;
  - une ligne dont le projet a disparu reste, avec le dernier passage `absent` ;
  - les lignes se trient par chemin.
- **S-34** L'outil ne réécrit la description que si elle change. Lire puis réécrire une
  description au format ne la change pas. Il relit avec le format la description qu'il va écrire
  et n'écrit rien si elle n'est pas lisible : un chemin vide, absolu, avec `..` ou avec un
  composant vide, ou un commit qui n'est pas hexadécimal, arrête l'outil.

## Commande `thkit status`

- **S-35** `thkit status [--repo <répertoire>]` affiche, pour chaque projet du dépôt : son chemin,
  ses sorties, ses fichiers, ses inclusions introuvables et ses avertissements. Puis elle affiche
  l'issue de suivi lue, si l'environnement de la forge est posé (S-21). Elle ne modifie rien.
- **S-36** Codes de sortie de l'outil :

  | Code | Sens |
  |---|---|
  | 0 | succès |
  | 1 | erreur : configuration, lecture, forge, ngkarst, issue de suivi illisible |
  | 2 | usage : option ou argument invalide |
