# Relais Assistant

Relais est un assistant de gestion de parc et de demandes utilisateurs écrit en Rust. L’IA fonctionne sur le poste ou, après accord par conversation, via un adaptateur vers une machine privée autorisée. Aucune IA cloud. Sa console, son API Rust et sa fenêtre utilisent le même contrôleur pour interroger des applications, enchaîner des commandes typées et vérifier les droits annoncés. Chaque produit conserve la connexion de l’utilisateur, ses règles métier et la validation finale des actes sensibles.

## Interroger WAPT et GLPI Pilot

Pour les applications Windows, [ouvrir Relais depuis GLPI Pilot puis lier WAPT](API.md#raccordement-des-applications-windows). Dans Relais, cochez les sources voulues puis ouvrez **Nouvelle conversation**. Laissez **Utiliser les commandes** activé. Les suggestions du chat sont modifiables avant l’envoi.

| Question | Ce que Relais consulte |
| --- | --- |
| Combien de postes dans WAPT et GLPI Pilot ? | Les deux compteurs accessibles, présentés séparément. La sélection de GLPI Pilot et le parc WAPT peuvent différer. |
| Quel est l’état du parc WAPT ? | Le bilan du parc, dont les erreurs et mises à jour signalées. |
| Quelles sont les rubriques de WAPT ? | Les rubriques accessibles. |
| Quelle est la date du relevé GLPI Pilot ? | La date et la taille du relevé. |
| Résume le ticket actif dans GLPI Pilot. | Le numéro et le titre du ticket partagé. |
| Cherche le ticket GLPI Pilot n° 7. | Les numéros et titres de la sélection approuvée. |
| Résume le parc WAPT et cherche dans GLPI Pilot les tickets sur « impression ». | Le bilan WAPT et une recherche GLPI Pilot après confirmation du terme. |

Ces lectures courantes fonctionnent en Rust sans modèle, même sur Mac. Pour les autres formulations, le moteur local ou privé peut proposer des lectures du catalogue. Chaque produit doit autoriser la personne connectée et filtrer les résultats à la source. Une recherche de titres ne donne ni le contenu complet du ticket ni sa résolution. Les échanges restent en mémoire pendant la session. Le journal ne sert pas à entraîner un modèle.

Les [connecteurs v1](API.md#recherche-dans-le-chat) sont fournis par les applications. Le dépôt contient le client et deux simulateurs locaux à données fictives. Il ne contient aucun accès préconfiguré à un parc réel.

## Piloter les interfaces liées

Quand une application publie des commandes de navigation, **Piloter** permet de demander au moteur local ou privé un parcours entre plusieurs outils. Les résultats restent dans le contrôleur Rust. Si plusieurs cibles sont possibles, choisissez une ligne puis vérifiez les paramètres avant l’envoi. Chaque changement de vue exige une confirmation de l’application. **Annuler**, **Échap** ou le masquage de Relais interrompent le pilotage et les étapes restantes.

Les [exemples de pilotage](API.md#pilotage-des-fenêtres) expliquent les références typées et le choix d’une cible en console. Ce mode est distinct des ZIP de lecture avec Relais `5e771c81`. Les fenêtres des produits doivent exposer la navigation dans leur catalogue avant de pouvoir être pilotées.

## Commencer par la console

```bash
cargo build --locked --bins --examples
cd target/debug
./relais-assistant help
./relais-assistant products
```

La commande `products` renvoie un tableau vide en l’absence de configuration. Pour essayer les deux produits fictifs, déclarer les exécutables `examples/exemple` et `examples/atelier` sous les noms `Exemple` et `Atelier` dans le fichier local [connexions.json décrit ici](API.md#ajouter-une-autre-application-dans-relais). Sous Windows, inclure le suffixe `.exe`. Les exemples ne publient rien. La suite de tests les configure dans un dossier temporaire isolé.

```bash
./relais-assistant catalog Exemple
./relais-assistant call Exemple inventory.count
printf '%s\n' 'link Exemple' 'link Atelier' 'new Exemple Atelier' \
  '{"op":"plan","steps":[{"id":"a","app":"Exemple","name":"inventory.count","args":{}},{"id":"b","app":"Atelier","name":"workspace.sections","args":{}}]}' \
  'wait' 'journal' 'quit' | ./relais-assistant session
```

Une requête par ligne. Les réponses JSON vont sur stdout, les diagnostics sur stderr. Les questions, les paramètres et les plans passent par stdin. Utiliser `session` sans pipe pour travailler en mode interactif. Les [commandes et codes de sortie](API.md#console-et-api-rust) décrivent aussi les confirmations, les résultats volumineux et le journal.

## Utiliser la fenêtre

Depuis la racine du dépôt, lancer `cargo run --locked`. Un produit peut aussi ouvrir Relais avec `--link`.

1. Lier une ou plusieurs applications puis choisir **Nouvelle conversation**. Les conversations existantes gardent leur sélection.
2. Déplier une source pour consulter son extrait ou filtrer ses commandes. Elles sont utilisables directement, même sans modèle.
3. Utiliser les suggestions de lecture. Pour la génération libre, employer le pack local ou choisir **Outils → IA privée déportée** dans une conversation vierge. Vérifier la destination et le périmètre avant d’accepter. Désactiver **Utiliser les commandes** pour limiter la réponse aux extraits et à l’historique.
4. Les lectures sans paramètre peuvent partir directement. Vérifier la destination et les valeurs avant toute autre transmission. Un produit doit encore confirmer les actes sensibles dans sa propre interface.
5. Consulter les résultats et le **Journal de la session**. Délier une application efface les conversations qui en dépendent.

Les conversations et les traces restent en mémoire jusqu’à la fermeture. Aucun port, téléchargement de modèle ou service résident. Les programmes de confiance et leur configuration restent à protéger sur le poste.

### Personnaliser le bureau

Sur un écran d’au moins 1 080 × 730 points, le **Trio assistance** réunit les conversations à gauche, l’échange actif en haut à droite et les sources et commandes en bas à droite. Le premier clic active le volet. Un lot de conversations sert à organiser des onglets. Aucune opération groupée sur les applications.

- Glisser un onglet, y compris **Catalogue**, pour le déplacer. Glisser la barre de titre d’un volet sur un autre pour les permuter. Avec le titre sélectionné, Alt et les flèches permutent les volets. Le seuil de glissement est de 7 points. Déplacer les séparateurs ou les sélectionner puis utiliser les flèches pour changer les proportions. Maj accélère le déplacement. Début ou un double clic recentre la séparation.
- L’icône du titre de l’échange détache la conversation dans une fenêtre interactive. **Alt D** garde un aperçu en lecture seule. La liste et le catalogue suivent les filtres de la session. **Pleine largeur** privilégie l’échange et **Répartir** permet aussi de placer plusieurs chats côte à côte.
- Ouvrir **Affichage → Personnaliser le bureau** avec **Alt P** pour modifier le thème, le côté et la largeur de la navigation (160 à 440 points), la longueur des titres, la hauteur des lignes (24 à 56 points) et l’ordre ou la visibilité des colonnes. Le sujet et le nom de commande restent visibles pour identifier la cible.
- Choisir une des trois **Présentations locales** puis **Mémoriser** pour y conserver les réglages visuels. **Appliquer** utilise les réglages choisis dans le bureau courant.
- **Enregistrer** conserve les réglages visuels par défaut dans `affichage.json` à côté du programme si le dossier autorise l’écriture. **Recharger** relit ces réglages. Une disposition mémorisée pour les écrans est prioritaire au lancement.

### Retrouver ses fenêtres au lancement

La fenêtre principale, les conversations détachées, le catalogue et les aperçus retrouvent leur écran et leur taille, même après un redimensionnement libre. Laisser ces fenêtres ouvertes et quitter depuis la fenêtre principale. Les fenêtres réduites reviennent visibles. Une fenêtre agrandie retrouve son état agrandi.

Dans **Alt P → Fenêtres au prochain lancement**, l’actualisation automatique est activée au départ. Pour figer un bureau, désactiver cette option puis cliquer sur **Mémoriser maintenant**. **Oublier les dispositions** efface les quatre dernières configurations d’écrans et suspend l’actualisation automatique. Les trois présentations de style restent disponibles.

Chaque disposition conserve aussi les réglages visuels, les volets, l’ordre des onglets, les épingles et l’onglet actif. Relais reconnaît les configurations par la géométrie des zones de travail. Avec un nouvel ensemble d’écrans, il adapte les positions et replace sur l’écran principal les fenêtres sans destination. Les données restent locales au compte du système.

Les conversations rouvrent vides. Aucun message, brouillon, filtre de recherche, compte, droit, moteur privé ou contenu des produits n’est enregistré. Après autorisation dans les applications, cliquer sur **Associer les sources cochées à cet onglet** pour réutiliser une fenêtre vide.

### Bureau et raccourcis

La colonne gauche regroupe les conversations par source. Le bouton de navigation la réaffiche dans les fenêtres étroites. Le bandeau permet de changer de thème, d’ouvrir le journal et de retrouver rapidement une conversation avec **Ctrl/Cmd K**. Le bouton **Masquer** ou **Ctrl/Cmd L** cache la session et ferme ses projections. Le masquage est visuel, sans verrouillage du poste.

- **Catalogue** liste les commandes disponibles des produits de la conversation. Le filtre **Indisponible** montre séparément les commandes signalées comme inaccessibles par les applications. Leur exécution reste bloquée. Filtrer par texte et par effet, trier par colonne, puis sélectionner une ligne pour voir sa fiche. Ctrl/Cmd permet une sélection multiple et Maj sélectionne une plage. Seule une sélection unique et visible permet d’ouvrir une commande.
- **Ctrl/Cmd T** ouvre une conversation. Les flèches gauche et droite, Début et Fin parcourent les onglets. Ajouter Alt pour déplacer le titre. Le clic droit permet d’épingler, de détacher ou de fermer un onglet.
- **Répartir** ou **Alt M** propose les moitiés horizontales et verticales, deux tiers, trois ou quatre volets. Glisser un onglet sur un bord montre le placement. Échap annule le glissement. **Alt Z** annule le placement. Le premier clic sur un volet inactif l’active.

### Travailler sur plusieurs écrans

1. Ouvrir les conversations avec **Ctrl/Cmd T**. Sur chaque onglet, utiliser **Alt Maj D**, le clic droit ou le menu **Répartir**. On peut aussi glisser une conversation hors du bureau. Les conversations et le catalogue peuvent rester ouverts simultanément dans des fenêtres distinctes. La flèche sortante signale un onglet détaché. Cliquer sur cet onglet demande à afficher sa fenêtre.
2. Choisir **Écran et position** dans chaque fenêtre, ou **Alt Espace** (**Alt E** si le système réserve ce raccourci). Cliquer sur l’écran de destination. Ouvrir à nouveau le menu pour choisir une moitié, un quart, une répartition un tiers et deux tiers, ou le centrage. Le clic droit sur l’onglet permet aussi de sélectionner directement un écran.
3. **Rattacher**, la croix de la fenêtre ou **Alt R** rend cet onglet au bureau, avec ses messages et sa saisie. Dans le bureau, **Alt R** rappelle toutes les fenêtres. Sans fenêtre interactive détachée, il réunit les volets.

Les confirmations restent dans le bureau principal. Le catalogue suit la conversation active du bureau. Une seule demande est traitée à la fois. Un placement ne lance aucune commande produit. Le masquage ferme les fenêtres secondaires. La révocation retire les échanges concernés. Le masquage ne remplace pas la disposition mémorisée par un bureau vide.

Le choix d’écran utilise les zones de travail de Windows et macOS. Le système peut ajuster les dimensions ou refuser le premier plan. Si un écran disparaît, Relais tente de recentrer les fenêtres devenues inaccessibles. Le rappel collectif reste disponible depuis le bureau.

## Moteur et limites

La génération CPU locale requiert Windows x64 et un pack Relais compatible placé à côté de l’exécutable. Les dossiers `Relais/bin` et `Relais/models` sont contrôlés avant le lancement ponctuel de llama-completion. Les poids et le moteur ne sont pas distribués ici. La console, les plans explicites, la fenêtre et les connecteurs fonctionnent sans ce pack.

Pour déporter l’IA, [configurer un adaptateur privé](API.md#ia-privée-déportée). Le client et le mode de traitement ponctuel sont inclus. Le transport privé entre machines reste à fournir et à contrôler par l’administrateur. Aucun fournisseur externe, accès réseau ou mécanisme de repli automatique n’est intégré. Le simulateur Rust `examples/moteur` teste toute la chaîne en local, sans modèle.

Le transport Windows, le catalogue de modèles et les contrôles du pack sont extraits de [GLPI Pilot, révision 6ba447d3](https://github.com/M4D135/GLPI-Pilot/tree/6ba447d3b2b1f697212241a8216087dbcf7e8880/rust/src). Relais se compile indépendamment de ce projet.

La couverture dépend du catalogue et des vérifications de chaque produit. La parité entre chaque clic et chaque commande reste un objectif. Les deux connecteurs d’exemple et les essais automatisés sont synthétiques. Le modèle reçoit une sélection limitée des commandes disponibles. Un plan hors catalogue ou mal formé est refusé.

## Vérifier

```bash
cargo fmt --all --check
cargo test --locked --no-default-features
cargo build --locked --bins --examples
cargo test --locked --workspace --all-targets -- --include-ignored
cargo clippy --locked --workspace --all-targets -- -D warnings
```

Le contrôle multiprocessus utilise les exemples compilés à la deuxième étape. L’option `--include-ignored` l’active sur Mac et Windows. La compilation sans les fonctionnalités par défaut permet d’utiliser uniquement la console et l’API.
