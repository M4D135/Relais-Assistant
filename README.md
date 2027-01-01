# Relais Assistant

Relais est une application de bureau pour interroger plusieurs sources dans la même conversation. Chaque produit décide des informations qu’il fournit. Les applications liées peuvent recevoir un brouillon après relecture. Le modèle ne dispose ni du canal de commande ni d’un moyen d’envoyer la réponse de lui-même.

## Essayer la fenêtre

Avec Rust, exécuter `cargo run --locked`. L’exécutable s’ouvre seul. Pour le lancer depuis un produit, utiliser `--link` et le [protocole local](API.md). Les conversations restent en mémoire. Fermer la fenêtre les efface.

1. Lier une application puis déplier sa fiche pour vérifier l’extrait reçu.
2. Cocher une ou plusieurs applications et choisir **Nouvelle conversation**. Les conversations déjà ouvertes conservent leurs propres sélections.
3. Poser une question. Les numéros entre crochets renvoient aux extraits consultables. Vérifier les réponses et leurs références.
4. Si le produit le permet, préparer un brouillon, relire le texte et confirmer sa destination. Une acceptation indique que le connecteur a reçu le brouillon. La publication éventuelle se décide dans le produit.
5. Délier une source efface les conversations qui en dépendent, y compris les réponses dérivées.

## Moteur

La génération CPU locale requiert Windows x64 et un pack Relais compatible placé à côté de l’exécutable. Les dossiers `Relais/bin` et `Relais/models` sont contrôlés avant le lancement ponctuel de llama-completion. Aucun poids, exécutable de modèle, compte, secret ou fichier de travail n’est distribué par ce dépôt. Sans pack, la fenêtre reste utilisable pour consulter les extraits et préparer un brouillon manuel.

Le transport Windows, le catalogue et les contrôles du pack sont extraits de [GLPI Pilot, révision 6ba447d3](https://github.com/M4D135/GLPI-Pilot/tree/6ba447d3b2b1f697212241a8216087dbcf7e8880/rust/src). L’application se compile sans GLPI Pilot. Les droits, les sessions et les actions métier restent dans les produits. Sur Mac, la fenêtre et les liaisons sont disponibles sans le moteur Windows.

## Vérifier

- `cargo test --locked --all-targets` vérifie les échanges, le catalogue et les refus.
- `cargo test --locked --no-default-features` teste le mode sans fenêtre.
- `cargo clippy --locked --all-targets -- -D warnings` contrôle les sources.
- `cargo build --locked --examples` génère un connecteur fictif qui garde ses brouillons en mémoire. Son identifiant est `Exemple`.

La première version du protocole permet de consulter des extraits et de proposer des brouillons. Elle ne comporte ni commande arbitraire, ni envoi automatique, ni contrôle d’un poste distant. Une application doit intégrer le protocole pour pouvoir être liée.
