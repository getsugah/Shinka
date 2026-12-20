# Shinka

Pour les essais GGUF demandés par l’utilisateur, télécharger les poids nécessaires dans un répertoire temporaire dédié, tester, puis supprimer les GGUF téléchargés pour l’essai, y compris les fragments partiels en cas d’échec. Traiter les variantes successivement. Un fragment identique vérifié peut être réutilisé jusqu’au dernier essai qui en dépend. Préserver tous les fichiers préexistants, les mesures et les références. Cette consigne ne déclenche aucun benchmark en arrière-plan.
