# Protocole local v1

Une ligne JSON UTF-8 terminée par LF par message, 16 384 octets maximum, champs inconnus refusés. Les canaux sont les entrées et sorties standard redirigées d’un processus enfant. Aucun serveur résident. Les noms d’applications identifient les sources à l’écran, ils ne prouvent aucun droit.

## Poser une question sans fenêtre

Démarrer `relais-assistant --ask`, écrire une ligne, lire une ligne puis attendre la fin du processus. Chaque requête est isolée. Le code de sortie vaut zéro en cas de réponse et 2 en cas de refus. Le champ de résultat est `answer` ou `error`, avec `v` égal à 1.

```json
{"v":1,"question":"Quelle date est indiquée ?","sources":[{"app":"Exemple","reference":"Note-7","revision":1,"title":"Prêt","excerpt":"Le prêt se termine le 15 avril.","draft":false}]}
```

## Ouvrir une conversation depuis une application

L’application vérifie l’exécutable, sa session et les droits de la personne, montre le contenu à transmettre puis lance `relais-assistant --link`. Elle écrit le message suivant sur l’entrée standard et garde le canal ouvert. Ne placer aucune donnée métier dans les arguments.

```json
{"v":1,"op":"link","source":{"app":"Exemple","reference":"Note-7","revision":1,"title":"Prêt","excerpt":"Le prêt se termine le 15 avril.","draft":true}}
```

Une source par application, jusqu’à huit par conversation. Les noms utilisent les lettres ASCII, les chiffres, le tiret et le soulignement. La révision est un entier strictement positif. Les limites en unités UTF-16 sont de 80 pour la référence, 180 pour le titre, 1 600 pour l’extrait, 1 200 pour la question et 4 000 pour un brouillon. Une entrée de modèle supérieure à 8 192 octets est refusée après retrait des anciens échanges complets. Préférer un extrait synthétique sans identifiant personnel. Une source en lecture seule utilise `draft: false`.

Tout changement de profil, d’installation, de droits ou de révision exige la fermeture du canal ou l’envoi de `{"v":1,"op":"revoke"}`. Relais invalide les conversations concernées. Pour le nouveau contexte, ouvrir une nouvelle liaison.

## Ajouter une autre application dans Relais

Installer son connecteur de confiance puis créer `connexions.json` à côté du programme dans un dossier protégé par le poste. Chaque entrée contient `app`, `executable` (chemin absolu local) et `sha256` (empreinte hexadécimale du fichier vérifiée indépendamment). Le fichier contient un tableau JSON. Il n’est jamais fourni par le modèle. Sous Windows, utiliser `Get-FileHash` sur le binaire contrôlé. Toute mise à jour du connecteur exige une nouvelle vérification.

Le bouton **Lier** vérifie l’empreinte et lance le programme avec le seul argument `--relais-stdio-v1`. Le connecteur émet la même ligne `link` sur sa sortie standard après autorisation. Il dispose de 30 secondes. L’exemple fourni simule cette opération avec des données fictives. Les deux sens d’ouverture utilisent ensuite les mêmes messages.

## Préparer un brouillon

Relais envoie au seul destinataire confirmé un texte relu, sa référence, sa révision et le nom des applications sources. Le destinataire doit vérifier les droits et la révision, refuser les doublons et demander un accord séparé pour toute action finale. Une seule demande est possible à la fois par destination. Deux destinations peuvent travailler en parallèle.

```json
{"v":1,"op":"prepare_draft","id":1,"revision":1,"reference":"Note-7","text":"Prévoir le retour le 15 avril.","origins":["Exemple"]}
{"v":1,"op":"receipt","id":1,"revision":1,"accepted":true}
```

La première ligne vient de Relais, la seconde du produit. Une réponse manquante reste incertaine. Aucune retransmission automatique. Une réponse de mauvaise révision, un identifiant incorrect ou la fin du canal invalident la liaison.
