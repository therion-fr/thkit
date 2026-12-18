# Flux de travail

```mermaid
sequenceDiagram
    actor dev as Développeur
    participant gitea as Gitea
    participant ci as CI
    participant claude as claude
    dev->>gitea: ticket, puis branche tristan/type/nom
    dev->>gitea: pull request, Closes le ticket
    dev->>gitea: demander la revue à claude
    par
        gitea->>ci: ci.yaml : lint, hygiene, test
        gitea->>ci: image.yaml : construction et contrôle
    and
        gitea->>claude: claude-review.yaml
        claude->>gitea: constats, puis approbation ou modifications
    end
    loop chaque constat
        dev->>gitea: corriger et pousser, ou refuser dans le fil
        dev->>gitea: redemander la revue à claude
    end
    dev->>gitea: fusion par squash : CI verte, approbation du commit de tête
    gitea->>ci: push sur main : CI, image main
```

{{#include ../../../../../CONTRIBUTING.md:flux}}
