# Protocole local v1

Une ligne JSON UTF-8 terminée par LF par message, 16 384 octets maximum, champs inconnus refusés. Les canaux sont les entrées et sorties standard redirigées d’un processus enfant. Aucun serveur résident. Les noms d’applications identifient les sources à l’écran, ils ne prouvent aucun droit.

## Poser une question sans fenêtre

Démarrer `relais-assistant --ask`, écrire une ligne, lire une ligne puis attendre la fin du processus. Chaque requête est isolée. Le code de sortie vaut zéro en cas de réponse et 2 en cas de refus. Le champ de résultat est `answer` ou `error`, avec `v` égal à 1.

```json
{"v":1,"question":"Quelle date est indiquée ?","sources":[{"app":"Exemple","reference":"Note-7","revision":1,"title":"Prêt","excerpt":"Le prêt se termine le 15 avril.","draft":false}]}
```

## IA privée déportée

Chaque nouvelle conversation démarre en mode `local`. Les appels isolés `--ask` et `run` restent locaux. Pour une conversation **sans échange**, sélectionner explicitement le moteur privé depuis la fenêtre ou une session. Un changement de moteur est refusé pendant une tâche de cette conversation. `chats` indique le moteur retenu. `clear` ou l’invalidation d’une source rétablit le mode local de la conversation effacée.

Créer un fichier protégé `moteur.json` à côté du programme. Il contient exactement une entrée dans un tableau au même format que `connexions.json`. Le nom `app` désigne l’adaptateur, `executable` son binaire local de confiance et `sha256` son empreinte. Relais conserve ce choix en mémoire et contrôle le fichier exécutable avant chaque utilisation. Pour une simulation locale, choisir le binaire d’exemple `moteur` et le connecteur `Exemple`.

```json
{"op":"link","app":"Exemple","catalog":true}
{"op":"new","apps":["Exemple"]}
{"op":"engine","mode":"private","confirmed":true}
{"op":"ask","question":"Un précédent pour une panne d’impression ?","tools":true}
{"op":"wait"}
```

Vérifier la commande fictive `tickets.search`, son paramètre et la source, confirmer uniquement l’identifiant affiché avec `approve`, puis saisir `wait`. La réponse synthétique cite le ticket fictif TEST-7. Pour revenir au poste, envoyer `{"op":"engine","mode":"local","confirmed":false}`.

### Adaptateur et moteur

Relais lance l’adaptateur avec le seul argument `--relais-ia-v1`. Une demande sur stdin, une réponse sur stdout, fin du flux et sortie à zéro. Chaque ligne UTF-8 compte au plus 16 384 octets avec LF. Un échec, un surplus de sortie ou un délai de 180 secondes interrompt la génération, sans renvoi à un autre moteur. Exemple de forme d’une demande de réponse et de sa sortie.

```json
{"v":1,"plan":false,"context":{"question":"Quelle est la prochaine étape ?","sources":[],"historique":[]}}
{"v":1,"ok":true,"code":0,"value":{"model":"simule","text":"Précisez la demande concernée."}}
```

Le contexte de 8 192 octets contient la question, les extraits choisis et jusqu’à six échanges complets. Avec `plan: true`, `outils` contient des paires application et commande. Le texte en retour doit être un plan JSON. Seul le client peut l’exécuter après validation. Pour une synthèse, le champ `résultats` peut contenir les observations du plan. Aucun login produit ni rôle d’affichage dans le contexte.

Sur un hôte privé Windows équipé du pack, `relais-assistant --relais-ia-v1` traite une demande puis se termine. Le transport entre postes est extérieur à Relais. L’administrateur doit autoriser et vérifier l’adaptateur, limiter son accès au seul hôte privé prévu, protéger le canal et interdire tout relais cloud ou enregistrement du contenu. L’empreinte vérifie le binaire local, elle ne garantit pas sa politique réseau. Aucun secret en argument, dans le contexte ou dans le fichier de configuration.

## Ouvrir une conversation depuis une application

L’application vérifie l’exécutable, sa session et les droits de la personne, montre le contenu à transmettre puis lance `relais-assistant --link`. Elle écrit le message suivant sur l’entrée standard et garde le canal ouvert. Ne placer aucune donnée métier dans les arguments.

```json
{"v":1,"op":"link","source":{"app":"Exemple","reference":"Note-7","revision":1,"title":"Prêt","excerpt":"Le prêt se termine le 15 avril.","draft":true}}
```

Une source par application, jusqu’à huit par conversation. Les noms utilisent les lettres ASCII, les chiffres, le tiret et le soulignement. La révision est un entier strictement positif. Les limites en unités UTF-16 sont de 80 pour la référence, 180 pour le titre, 1 600 pour l’extrait, 1 200 pour la question et 4 000 pour un brouillon. Une entrée de modèle supérieure à 8 192 octets est refusée après retrait des anciens échanges complets. Préférer un extrait synthétique sans identifiant personnel. Une source en lecture seule utilise `draft: false`.

Tout changement de profil, d’installation, de droits ou de révision exige la fermeture du canal ou l’envoi de `{"v":1,"op":"revoke"}`. Relais invalide les conversations concernées. Pour le nouveau contexte, ouvrir une nouvelle liaison.

## Ajouter une autre application dans Relais

Installer son connecteur de confiance puis créer `connexions.json` à côté du programme dans un dossier protégé par le poste. Chaque entrée contient `app`, `executable` (chemin absolu local) et `sha256` (empreinte hexadécimale du fichier vérifiée indépendamment). Le fichier contient un tableau JSON. Il n’est jamais fourni par le modèle. Sous Windows, utiliser `Get-FileHash` sur le binaire contrôlé. Toute mise à jour du connecteur exige une nouvelle vérification.

Le bouton **Lier** vérifie l’empreinte et lance le programme avec le seul argument `--relais-stdio-v1`. Le connecteur émet la même ligne `link` sur sa sortie standard après autorisation. Relais attend l’ouverture pendant 30 secondes, ou cinq minutes pour WAPT afin de laisser le temps de valider la liaison et de charger le relevé. Le délai ne prolonge jamais les droits accordés par une application. L’exemple fourni simule cette opération avec des données fictives. Les deux sens d’ouverture utilisent ensuite les mêmes messages.

## Préparer un brouillon

Relais envoie au seul destinataire confirmé un texte relu, sa référence, sa révision et le nom des applications sources. Le destinataire doit vérifier les droits et la révision, refuser les doublons et demander un accord séparé pour toute action finale. Une seule demande est possible à la fois par destination. Deux destinations peuvent travailler en parallèle.

```json
{"v":1,"op":"prepare_draft","id":1,"revision":1,"reference":"Note-7","text":"Prévoir le retour le 15 avril.","origins":["Exemple"]}
{"v":1,"op":"receipt","id":1,"revision":1,"accepted":true}
```

La première ligne vient de Relais, la seconde du produit. Une réponse manquante reste incertaine. Aucune retransmission automatique. Une réponse de mauvaise révision, un identifiant incorrect ou la fin du canal invalident la liaison.

## Session produit et catalogue

La liaison v1 historique reste valable seule pour les extraits et brouillons. Un produit qui expose des commandes envoie ensuite un seul message `login` puis une ou plusieurs pages `catalog` sur le même canal. Il authentifie l’utilisateur dans sa propre interface. Le nom d’affichage et le rôle sont destinés à l’interface de Relais. Ils ne sont jamais inclus dans la demande au modèle.

```json
{"op":"login","v":1,"revision":1,"account":"Démo","role":"Lecture","expires":2000000000}
{"op":"catalog","v":1,"revision":1,"page":0,"last":false,"commands":[{"name":"inventory.count","description":"Compter les appareils fictifs","effect":"read","params":{}}]}
{"op":"catalog","v":1,"revision":1,"page":1,"last":true,"commands":[{"name":"inventory.summary","description":"Résumer le parc fictif","effect":"read","params":{}}]}
```

- `expires` est une échéance Unix en secondes. Toutes les révisions doivent correspondre à la source. Un second login, un changement de droits ou de révision, l’expiration, une page invalide ou la fermeture du canal invalident la liaison et ses conversations. Le produit doit signaler toute perte d’autorisation par `revoke` ou fermer son canal.
- Les pages sont consécutives à partir de zéro, sans doublons de noms. Les commandes deviennent accessibles uniquement après `last: true`. Une page intermédiaire doit contenir au moins une commande. Maximum de 100 000 commandes par produit. Le délai entre pages est de 30 secondes.
- Les noms de commande, paramètres et étapes ont de 1 à 100 caractères ASCII parmi les lettres, chiffres, points, tirets et soulignements. La description est limitée à 240 unités UTF-16. Les 32 paramètres possibles sont tous obligatoires. Les types sont `text` (1 à 4 000 unités UTF-16, contenu non blanc), `integer` (entier signé ou non signé sur 64 bits) ou `boolean`.
- Les effets sont `read`, `navigate`, `draft`, `write` et `unavailable`. Le dernier signale une commande inaccessible. Seules les lectures sans paramètre passent sans confirmation dans Relais. Les autres appels présentent les valeurs résolues avant transmission, y compris les résultats d’un autre produit. Le produit vérifie lui-même les droits en vigueur avant chaque opération et recueille la confirmation de tout acte sensible.

Relais envoie un appel et le produit répond avec le même identifiant et la même révision.

```json
{"op":"call","v":1,"id":1,"revision":1,"name":"inventory.count","args":{}}
{"op":"result","v":1,"id":1,"revision":1,"ok":true,"value":{"count":3}}
```

Un appel en vol par liaison, avec un identifiant positif croissant attribué par Relais. Le produit réserve l’identifiant avant d’agir, y compris si l’opération échoue. Le crate `relais-api` fournit `read`, `Catalog::receive`, `Catalog::reserve` et les types du protocole. `missing` compare un inventaire de l’interface au catalogue accessible. Cette comparaison ne prouve pas l’équivalence des comportements.

Une réponse `ok: false` arrête le plan. Une réponse inattendue, un mauvais identifiant ou un délai de 180 secondes sans réponse invalident la liaison. Aucune relance implicite. L’annulation arrête les futures étapes et ignore les réponses tardives. Vérifier dans le produit les effets des appels déjà partis.

### Confidentialité

Le connecteur doit filtrer les extraits, paramètres, descriptions et résultats à la source. Aucune donnée d’authentification, aucun secret ni jeton de session ne doit entrer dans ces messages. Les résultats peuvent être affichés, repris dans un autre appel après accord ou fournis au moteur choisi pour la synthèse. Relais écarte les champs d’authentification usuels. Ce contrôle ne peut pas identifier un secret arbitraire dans du texte libre. Les questions et les brouillons doivent aussi en être exempts.

### Raccordement des applications Windows

1. Vérifier que la version de GLPI Pilot autorise l’empreinte du binaire graphique de Relais. Le contrôle Windows de ce dépôt fournit l’empreinte dans le journal de compilation et dans `relais-assistant.sha256`. Une nouvelle empreinte doit être reconnue par GLPI Pilot avant tout transfert. Placer le binaire contrôlé dans `Relais-Assistant/relais-assistant.exe` à côté de GLPI Pilot.
2. Pour une première configuration, lancer `relais-assistant bind-wapt`. Écrire sur l’entrée standard une ligne JSON contenant uniquement `app` (nom exact déclaré par le produit), `executable` (chemin absolu du binaire WAPT qui accepte `--relais-stdio-v1`) et `sha256` (empreinte de confiance vérifiée séparément). La commande contrôle le fichier, crée `connexions.json` avec le profil WAPT et renvoie `configured: true`, `connected: false`. Elle ne lance rien et refuse tout écrasement. Si le fichier existe, conserver les entrées en place et ajouter le profil à la main. Aucun identifiant de connexion dans ce fichier.
3. Dans GLPI Pilot, ouvrir la session autorisée, choisir le relevé, le ticket actif ou les tickets à rechercher puis valider le partage avec Relais. GLPI Pilot lance lui-même Relais avec `--link`. Seule la sélection validée est consultable. Ne pas enregistrer le programme principal de GLPI Pilot comme connecteur sortant.
4. Dans cette même fenêtre de Relais, choisir **Lier WAPT**. Valider le partage dans WAPT et ouvrir le relevé avec le compte voulu. Si le profil interdit l’accès, ne pas relancer avec un autre compte automatiquement. Vérifier les deux sessions, sélectionner les deux produits puis choisir **Nouvelle conversation**.
5. Poser une question en lecture. Un seul ticket partagé donne accès à `ticket.summary`. Une sélection de numéros et de titres donne accès à `tickets.search` si le produit le permet. Les deux autorisations sont distinctes. Les droits restent propres à chaque session et indépendants entre applications. Relais ne vérifie pas que deux comptes appartiennent à la même personne.

## Recherche dans le chat

La fenêtre et la requête de session `ask` utilisent le même contrôleur. Le mode de recherche concerne les conversations composées de `wapt`, de `glpi-pilot` ou des deux. Le nom logique est reconnu sans distinction de casse. Le nom transmis doit toujours correspondre exactement à celui du connecteur. Deux variantes du même nom ou une source étrangère dans cette conversation font refuser la recherche. Les exemples génériques restent indépendants.

Si le connecteur WAPT utilise un identifiant technique différent, garder son nom exact dans `app` et ajouter `"profile":"wapt"` à son entrée dans `connexions.json`. Le profil local est lu au démarrage. Il est unique et incompatible avec une seconde entrée WAPT ou avec l’identifiant réservé `glpi-pilot`. Il choisit le vocabulaire du chat sans modifier les noms du transport et du journal, les permissions ou les commandes. Redémarrer Relais après modification.

| Produit | Lecture | Paramètres | Résultat utilisé |
| --- | --- | --- | --- |
| WAPT et GLPI Pilot | `inventory.count` | `{}` | Entier positif ou nul, ou champ `count`. |
| WAPT | `inventory.summary` | `{}` | `total` et, si disponibles, `ok`, `upgrade`, `error`, `other`. |
| GLPI Pilot | `inventory.summary` | `{}` | Lignes du relevé et date de lecture dans `rows` et `readAt`. |
| GLPI Pilot | `ticket.summary` | `{}` | Numéro et titre du ticket actif approuvé. |
| WAPT et GLPI Pilot | `workspace.sections` | `{}` | Liste de noms de rubriques. |
| GLPI Pilot | `tickets.search` | `{"query":"text"}` dans le catalogue | Liste de numéros et titres autorisés. Le chat conserve uniquement `id` et `title`. |

Pour une simulation isolée, compiler les exemples. Dans le fichier local `connexions.json`, associer `wapt` à `simulation-wapt` et `glpi-pilot` à `simulation-glpi-pilot` avec leurs chemins absolus et empreintes vérifiées. Ouvrir `relais-assistant session` et saisir les lignes suivantes.

```text
link glpi-pilot
link wapt
new glpi-pilot wapt
{"op":"ask","question":"Résume le parc WAPT et cherche dans GLPI Pilot les tickets sur « impression ».","tools":true}
wait
```

Le bilan WAPT ne prend aucun paramètre. Pour GLPI Pilot, vérifier le produit, le compte, `tickets.search` et la valeur de `query` dans la réponse `review`. Seul ce terme est proposé à GLPI Pilot. Saisir `approve` suivi de l’identifiant affiché, puis `wait`, ou saisir `cancel`. Utiliser `journal` pour retrouver les événements du même plan, sans saisie ni résultat. Les simulateurs renvoient quatre postes dont un en erreur et le ticket fictif n° 7. Le test automatisé `chat_reads_only_selected_products_without_a_model` crée sa propre configuration temporaire.

La recherche directe reconnaît des formulations françaises courantes. Pour les tickets, indiquer un numéro ou un sujet unique entre guillemets, limité à 110 octets UTF-8. Une lecture connue exige un catalogue complet, une session valide, l’effet `read` et les paramètres exacts. Si une lecture manque au catalogue, l’autre peut aboutir avec une indication de cette limite. Si aucune n’est disponible, la demande échoue. Un refus à l’exécution interrompt le plan sans publier de résultat partiel. Un changement d’identité, une expiration ou une révocation efface les conversations concernées.

Si une question libre nécessite le modèle, seules les lectures des produits retenus peuvent être proposées dans ce mode. Une question limitée à un produit dans une conversation commune exclut l’autre extrait et l’historique commun du contexte envoyé au moteur. Les questions directes reconnues sont traitées sans appeler le moteur, même si un adaptateur privé est sélectionné. Avec `tools: false`, aucune commande n’est envoyée aux produits.

## Plans

Le premier exemple du README illustre deux lectures indépendantes. Voici un transfert typé entre les deux connecteurs fictifs.

```json
{"steps":[{"id":"a","app":"Exemple","name":"inventory.count","args":{}},{"id":"b","app":"Atelier","name":"preview","args":{"count":{"from":"a","pointer":"/count"}},"after":["a"]}]}
```

Les 1 à 32 étapes ont des identifiants uniques. `after` et `from` ne peuvent désigner que des étapes antérieures. Le pointeur JSON vide désigne le résultat entier. Utiliser `~1` pour une barre oblique et `~0` pour un tilde. Le graphe, les catalogues et les paramètres littéraux sont validés avant le premier appel. Les références sont vérifiées à la résolution, sans conversion de type. Les applications indépendantes avancent en parallèle. Chaque application respecte l’ordre de ses étapes. Une erreur arrête les étapes restantes.

Le moteur peut proposer un plan à partir des outils de la conversation. Une proposition vide demande une réponse sans appel. Seuls les outils présentés au modèle sont recevables. Relais classe les commandes par mot-clé, alterne les produits et conserve au plus 64 candidats par produit dans la limite de 8 192 octets. L’accès direct au catalogue reste disponible. La synthèse reçoit les résultats comme données. Si elle échoue ou dépasse le contexte, les résultats restent consultables. Aucun texte généré n’est interprété comme une commande système.

### Pilotage des fenêtres

Cette fonction est postérieure à la compilation de lecture `5e771c81`. Les ZIP de cette recette conservent leurs catalogues de lecture. Une application doit annoncer de vraies commandes `navigate` pour permettre de piloter sa fenêtre. Les commandes de placement `view` restent propres au bureau de Relais. Aucun pilotage par coordonnées, script ou service réseau.

Avec **Piloter** ou `{"op":"pilot","question":"Ouvre dans Exemple une rubrique de l’Atelier."}` en session, le moteur local ou privé reçoit la consigne et les descriptions de commandes de la conversation. Le contrôleur exclut les extraits, l’historique, les comptes des sessions et les résultats du plan. Le modèle propose un graphe. Le contrôleur vérifie chaque étape contre le catalogue actif. Avec `pilot_plan`, l’opérateur fournit le graphe directement. Dans les deux cas, les opérations sont limitées à `read` et `navigate`, avec au moins une navigation. Elles restent séquentielles, même entre applications.

Exemple à essayer en session avec les deux programmes fictifs Exemple et Atelier. Cette démo simule l’accusé d’affichage.

```text
link Exemple
link Atelier
new Exemple Atelier
{"op":"pilot_plan","steps":[{"id":"list","app":"Atelier","name":"workspace.sections","args":{}},{"id":"show","app":"Exemple","name":"view.open","args":{"section":{"from":"list","pointer":"","pick":{"value":"","label":""}}}}]}
wait
```

- `pick` désigne un tableau par le pointeur `pointer`. Les deux chemins `value` et `label` sont relatifs à chaque ligne. Par exemple, `{"from":"stock","pointer":"/machines","pick":{"value":"/id","label":"/name"}}`. Utiliser des libellés distincts et non sensibles. Chaque cible doit posséder une valeur unique. Un accès direct par indice est refusé.
- Une liste vide arrête le parcours. La cible unique passe à la vérification. Entre 2 et 100 résultats, `state: "choice"` présente les libellés. Répondre par `choose ID INDEX` avec `choice.id` et un index à partir de zéro, puis `wait`. La sélection reste la même pour les références au même tableau dans le plan.
- Le choix ne vaut pas confirmation. Au stade `review`, contrôler l’application, le compte, la commande et ses paramètres résolus. Accepter avec `approve ID` pour cet appel seulement, puis `wait`, ou arrêter avec `cancel`. L’application doit encore contrôler les droits, la cible et l’état de sa fenêtre. Les actions déjà acceptées restent à vérifier dans le produit.
- Une navigation exige `ok: true` et un résultat `{"opened":true}` pour une vue affichée ou `{"focused":true}` pour la prise de focus. Répondre par un refus si le système rejette la demande, si la cible n’est pas effectivement affichée ou si le changement risque de perdre une saisie. Au moindre refus le parcours s’arrête. Le compte rendu final conserve les noms des opérations confirmées, sans les données de travail.
- Le rapprochement facultatif par demandeur réserve `tickets.requester` à un ticket déjà affiché par `tickets.open` avec le même `id`. Seul `inventory.by_user` de WAPT peut consommer son champ `/login` après validation. GLPI Pilot doit attester le compte unique et son domaine, obtenir le consentement ponctuel et supprimer cette capacité du catalogue si la source est ambiguë. Un libellé, un matricule ou un numéro GLPI ne suffit pas. Le compte doit être qualifié par son domaine. Pour ce parcours, la commande suivante `inventory.open` reçoit le champ `/id` par `pick` sur `/machines`, avec le libellé `/name`. Le produit destinataire doit vérifier la correspondance exacte et les droits sur la fiche. Ces capacités ne sont pas garanties par le protocole v1.

## Console et API Rust

Le protocole de console est distinct des messages v1 échangés avec les produits. L’API Rust expose `commands::Request`, `controller::Assistant::request` et `Assistant::poll`. Le registre de chaque produit, les validations et l’exécution sont communs avec la fenêtre. Une intégration Rust continue à appeler `poll` pendant les périodes d’inactivité.

| Invocation | Comportement |
| --- | --- |
| `bind-wapt` | Vérifier le connecteur WAPT fourni sur stdin et créer sa configuration locale sans le lancer. |
| `help`, `products` | Décrire la console ou lister les noms configurés, sans lancer les produits. |
| `catalog APP` | Ouvrir le produit indiqué et lire la première page disponible. |
| `call APP NOM` | Appeler sans paramètre. Avec `--stdin`, lire un objet JSON d’arguments sur stdin. |
| `plan` | Lire sur stdin un plan comme ci-dessus. |
| `run` | Lire sur stdin une requête JSON unique parmi `help`, `products`, `catalog`, `call`, `plan` et `ask`. Les produits explicitement nommés sont ouverts pour les commandes et plans. |
| `session` ou `--session` | Conserver les liaisons et conversations en mémoire, une requête par ligne, jusqu’à `quit` ou la fin de stdin. |

La console renvoie une ligne JSON avec `v: 1`, `ok`, `code` et `value` ou `error`. Les diagnostics génériques vont sur stderr. En mode ponctuel, le code de sortie vaut 0 pour un succès, 2 pour une requête invalide, 3 pour un contexte périmé, 4 si une confirmation en session est nécessaire, 5 pour un autre échec et 64 pour un usage CLI inconnu. Une session répond avec le code de chaque requête et sort normalement à zéro. Une ligne tronquée ou trop grande termine la session. Les modes historiques `--ask` et `--link` conservent leurs formats.

### Session interactive

Les commandes simples du README se saisissent directement au clavier. Le format JSON donne accès à toutes les opérations. Utiliser une ligne par requête et attendre la réponse avant de confirmer. Exemple fictif avec un appel paramétré.

```json
{"op":"link","app":"Atelier","catalog":true}
{"op":"new","apps":["Atelier"]}
{"op":"call","app":"Atelier","name":"preview","args":{"count":3}}
{"op":"wait"}
```

Attendre `state: "review"`, vérifier `app`, `effect`, `call.name` et `call.args`, puis saisir `approve 1` uniquement si `call.id` vaut 1. Utiliser `cancel` pour refuser. Un nouvel appel de `wait` fournit le prochain résultat ou la prochaine demande de confirmation.

| Opération JSON | Champs et usage |
| --- | --- |
| `help`, `products`, `links` | Aide, produits configurés et sessions ouvertes. |
| `link`, `unlink`, `source` | `app`. Pour `link`, `catalog: true` attend aussi le catalogue. Le raccourci interactif `link APP` active cette attente. Omettre ce champ en JSON pour un produit v1 à extraits seuls. |
| `catalog` | `app`, puis `offset` facultatif. Continuer avec la valeur de `next` jusqu’à `null`. |
| `new`, `chats`, `select`, `clear` | Liste `apps` pour la nouvelle conversation, liste des conversations par 25 avec `offset`, sélection par `index` à partir de zéro ou effacement de la conversation courante. |
| `engine` | `mode` parmi `local` et `private`, booléen `confirmed` obligatoire. Le mode privé exige `true`. |
| `ask` | `question` et booléen `tools` pour inclure ou exclure la planification. |
| `pilot`, `pilot_plan` | Consigne `question` pour le moteur ou `steps` validées directement, en session. |
| `choose` | Identifiant du choix `id` et position `index`, à partir de zéro. |
| `call`, `plan` | `app`, `name`, `args` pour un appel, ou `steps` pour un plan. Seules les sources de la conversation sont admises. |
| `status`, `wait`, `approve`, `cancel` | État immédiat, attente du prochain arrêt, confirmation par `id` ou annulation. Une seule tâche à la fois, plusieurs produits par tâche. |
| `turn` | `index` d’échange à partir de zéro. Pour une réponse découpée, concaténer les `chunk` des `part` successives à partir de zéro jusqu’à `last: true` puis lire le JSON. Utiliser une session pour conserver les résultats longs. |
| `draft` | `app`, `text` et `confirmed: true` après relecture explicite par l’utilisateur. Attendre l’accusé du produit. |
| `journal`, `quit` | Journal par 32 entrées avec `offset` facultatif ou fermeture de la session. |

### Journal de la session

Le journal local retient les 512 dernières entrées en mémoire. Chaque entrée associe un numéro local de plan à un événement. La corrélation produit s’effectue par `(app, revision, id)` dans une même liaison. Le numéro de plan ne modifie pas la trame v1.

```json
{"plan":1,"event":{"ts":1900000000,"app":"Exemple","revision":1,"id":1,"name":"inventory.count","origin":"cli","status":"ok"}}
```

`ts` est en secondes Unix. L’origine vaut `cli`, `gui`, `relais` ou `api`. Les états possibles sont `started`, `ok`, `denied`, `error` et `cancelled`. Une tentative en attente de confirmation est marquée `started`. Un refus de nom inconnu utilise `unknown`. Le journal exclut saisies, arguments, identités, sorties et résultats.

### Bureau partagé

En mode session, `desktop` décrit les onglets ouverts, les onglets épinglés, les volets, l’index actif et les projections. `view` applique une modification typée avec les mêmes règles que dans la fenêtre. La CLI travaille sans fenêtre native. Seules les actions explicites `save` et `save_preset` enregistrent des préférences de présentation.

```json
{"op":"new","apps":[]}
{"op":"view","change":{"action":"arrange","layout":"left","index":1}}
{"op":"view","change":{"action":"pin","index":1}}
{"op":"view","change":{"action":"float","tab":{"chat":1},"screen":2,"slot":0}}
{"op":"view","change":{"action":"float","tab":"catalog","screen":2,"slot":1}}
{"op":"view","change":{"action":"recall","tab":"catalog"}}
{"op":"view","change":{"action":"recall"}}
{"op":"desktop"}
{"op":"view","change":{"action":"undo"}}
```

- `select`, `pin`, `close`, `detach` et `attach` prennent un `index` de conversation. Épingler à nouveau libère l’onglet. La fermeture d’un onglet conserve sa conversation dans l’arborescence.
- `float` détache un onglet interactif ou déplace sa fenêtre. `tab` vaut `{"chat":1}` pour la conversation d’index 1 ou `"catalog"` pour le catalogue. Le champ facultatif `screen` numérote les écrans à partir de 1, principal en premier. Le champ facultatif `slot` va de 0 à 12. Sans écran explicite, le placement se fait sur l’écran courant. La liste `windows` décrit les demandes de la session. La console sans interface ne détecte pas les écrans physiques.
- Les emplacements 0 à 3 correspondent aux moitiés gauche, droite, haute et basse. Les positions 4 à 7 correspondent aux quarts haut gauche, haut droit, bas gauche et bas droit. Les positions 8 à 11 représentent deux tiers gauche, un tiers droit, un tiers gauche et deux tiers droit. La position 12 centre la fenêtre.
- `recall` avec `tab` rattache une seule fenêtre. Sans `tab`, la commande rappelle toutes les fenêtres sans changer la disposition des volets. `detach` et `attach` restent réservés aux aperçus en lecture seule.
- `move` prend un `index` et la position `to` dans la barre à partir de zéro. Les onglets épinglés restent regroupés à gauche.
- `arrange` reçoit un `index` facultatif et la disposition `layout` parmi `single`, `left`, `right`, `top`, `bottom`, `wide`, `trio` et `grid`. Il faut autant d’onglets ouverts que de volets.
- `undo` restaure le dernier placement. `merge` réunit les volets et ferme les projections. `back` et `forward` parcourent l’historique de navigation.

Le bureau référence les conversations en mémoire. Un changement de disposition n’envoie pas de commande au produit et ne recopie pas les messages. Les projections sont réservées à la lecture. Elles se ferment au masquage de l’affichage ou à la révocation d’une de leurs sources.

### Présentation personnalisée

La commande `desktop` décrit les préférences dans `settings`. L’action `customize` remplace cette structure. Les champs absents retrouvent leurs valeurs par défaut. Pour ne changer qu’un réglage, partir de la structure complète renvoyée par `desktop`. Le moteur de commandes valide les valeurs avant toute modification.

```json
{"op":"view","change":{"action":"overview","enabled":true}}
{"op":"view","change":{"action":"customize","settings":{"order":[1,0,2],"split":[55,48],"theme":"light","commands":{"order":[1,0,2,3],"visible":[true,true,true,false]}}}}
{"op":"view","change":{"action":"save"}}
{"op":"view","change":{"action":"restore"}}
{"op":"view","change":{"action":"save_preset","slot":2}}
{"op":"view","change":{"action":"load_preset","slot":2}}
```

- `overview` choisit le trio d’assistance sur écran compatible. Le placement `arrange` avec `layout: "trio"` concerne trois conversations distinctes. Les projections de la liste et des commandes utilisent `project`, avec `panel` parmi `conversations` et `commands` et un booléen `open`.
- `order` distribue les volets 0 (conversations), 1 (échange), 2 (commandes) entre la gauche, le haut à droite et le bas à droite. `split` indique la largeur à gauche et la hauteur en haut à droite en pourcentage, de 30 à 70. Les minima d’affichage limitent la taille effective.
- `conversations` et `commands` contiennent la permutation `order` de 0 à 3 et les booléens `visible` indexés dans l’ordre d’origine. Les colonnes d’origine sont numéro, sujet, applications, échanges et, pour les commandes, nom, produit, effet, description. Le sujet et le nom de commande ne peuvent pas être masqués.
- `theme` accepte `system`, `light` et `dark`. `sidebar_right` et `collapsed` sont des booléens. `sidebar_width` va de 160 à 440, `row_height` de 24 à 56, `tab_length` de 12 à 60. `catalog_slot` indique la position de l’onglet Catalogue à partir de zéro, limitée au nombre d’onglets visibles lors du rendu.
- Les réglages sont conservés dans `affichage.json` à côté de l’exécutable. Les commandes de session ne restaurent le fichier que sur demande. La fenêtre le lit à l’ouverture. Aucun état de conversation ou d’autorisation dans ce fichier.
- `save_preset` et `load_preset` écrivent et lisent une présentation locale numérotée de 1 à 3 dans `affichage-1.json` à `affichage-3.json`. Une lecture sans sauvegarde échoue et préserve le bureau actuel. Ces emplacements sont indépendants du réglage au démarrage.

### Reprise graphique locale

La fenêtre native effectue une sauvegarde après stabilisation du bureau et à la fermeture normale si une modification reste en attente. `fenetres-v1.json` est propre à l’utilisateur, dans le sous-dossier `Relais-Assistant` de `LOCALAPPDATA` sous Windows ou de `Library/Application Support` sous macOS. Les processus en console n’y écrivent pas. L’écriture se fait par remplacement après validation. Un fichier mal formé est conservé sans être appliqué.

Le fichier contient jusqu’à quatre configurations identifiées par les rectangles des zones de travail, sans identifiant matériel. Chaque configuration comporte des indices d’onglets, des réglages de présentation et les rectangles des fenêtres. La reprise est bornée à 65 fenêtres avec le bureau principal, 64 écrans et 4 096 emplacements de conversation. Les positions trop grandes sont ajustées à l’espace disponible. Aucune reprise de canal, d’identité ou de saisie.

Après une liaison autorisée, la commande suivante associe à l’onglet vide désigné une source déjà disponible dans cette session. Elle conserve le placement et ne change pas l’onglet actif.

```json
{"op":"use_sources","index":0,"apps":["Exemple"]}
```

La commande accepte jusqu’à huit sources distinctes et vivantes. Une source inconnue, une saisie, un historique, une liaison existante dans l’onglet, un moteur privé ou une tâche en cours empêchent le remplacement. Une erreur laisse l’onglet intact.
