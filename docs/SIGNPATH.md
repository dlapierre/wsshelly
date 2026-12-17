# Signature du code — SignPath Foundation

## Pourquoi

Les exécutables publiés ne sont pas signés numériquement : Windows SmartScreen
affiche donc « application non fiable » au premier lancement sur un PC où le fichier
vient d'être téléchargé. La seule façon de supprimer cet avertissement pour tous les
utilisateurs est de **signer l'exécutable avec un certificat de signature de code
reconnu**.

[SignPath Foundation](https://signpath.org/foundation) offre gratuitement ce service
aux projets open source dont la candidature est acceptée (validation de quelques
jours, non garantie). Ce dépôt est préparé pour cette candidature :

- licence open source **MIT** (`LICENSE`) ;
- dépôt public actif : <https://github.com/dlapierre/wsshelly> ;
- build reproductible en CI GitHub Actions : `.github/workflows/build.yml`
  (tests Rust + frontend, build MSVC, artefact `wsshelly.exe`).

Tant que la signature n'est pas active, l'avertissement SmartScreen demeure : voir la
section « Avertissement Windows » du [README](../README.md#avertissement-windows-application-non-fiable-smartscreen)
(`Informations complémentaires` → `Exécuter quand même`, ou `Unblock-File`).

## 1. Déposer la candidature (à faire par le mainteneur)

1. Créer un compte sur <https://app.signpath.io> (ou se connecter avec GitHub).
2. Installer l'application GitHub **SignPath** sur le dépôt `dlapierre/wsshelly`
   (GitHub → Settings → Applications → SignPath → Configure → sélectionner le dépôt).
3. Remplir le formulaire de candidature SignPath Foundation :
   <https://signpath.org/foundation#application>
   - projet : `WSShelly` ;
   - URL du dépôt : `https://github.com/dlapierre/wsshelly` ;
   - licence : MIT ;
   - description : application de bureau Windows (Rust/Tauri) d'administration de VM
     Linux en SSH (sessions, terminal, bibliothèque de commandes), sans télémétrie,
     secrets chiffrés DPAPI ; build CI : `.github/workflows/build.yml` ;
   - type d'artefact à signer : `wsshelly.exe` (Windows x64, MSVC).

## 2. Après acceptation : configurer SignPath

Dans SignPath :
1. Créer (ou faire créer par SignPath) le projet `wsshelly` et une politique de
   signature `release-signing` (et éventuellement `test-signing`).
2. Créer un jeton d'API pour le compte de service de signature.

Dans GitHub (Settings → Secrets and variables → Actions) :
- secret `SIGNPATH_API_TOKEN` : le jeton d'API SignPath ;
- variable `SIGNPATH_ORGANIZATION_ID` : l'identifiant de l'organisation SignPath ;
- variable `SIGNPATH_PROJECT_SLUG` : `wsshelly` ;
- variable `SIGNPATH_POLICY_SLUG` : `release-signing`.

## 3. Activer la signature dans le workflow

Remplacer le commentaire final de `.github/workflows/build.yml` par les étapes
ci-dessous (vérifier les noms d'entrées de l'action sur la documentation SignPath au
moment de l'activation) :

```yaml
      - name: Demander la signature SignPath
        if: startsWith(github.ref, 'refs/tags/v')
        uses: signpath/github-action-submit-signing-request@v1
        with:
          api-token: ${{ secrets.SIGNPATH_API_TOKEN }}
          organization-id: ${{ vars.SIGNPATH_ORGANIZATION_ID }}
          project-slug: ${{ vars.SIGNPATH_PROJECT_SLUG }}
          signing-policy-slug: ${{ vars.SIGNPATH_POLICY_SLUG }}
          github-artifact-id: ${{ steps.upload-unsigned.outputs.artifact-id }}
          wait-for-completion: true
          output-artifact-directory: signed

      - name: Publier l'artefact signé
        if: startsWith(github.ref, 'refs/tags/v')
        uses: actions/upload-artifact@v4
        with:
          name: wsshelly-windows-x64-signed
          path: signed/wsshelly.exe
          if-no-files-found: error
```

## 4. Publier une release signée

1. Pousser un tag (`git tag v0.2.1 && git push origin v0.2.1`).
2. Le workflow `build` construit, teste et signe l'exécutable ; récupérer l'artefact
   `wsshelly-windows-x64-signed`.
3. Remplacer l'exécutable de la release GitHub par la version signée :

   ```powershell
   gh release upload v0.2.1 signed\wsshelly.exe --clobber
   ```

4. Vérifier la signature (Propriétés → Signatures numériques, ou
   `Get-AuthenticodeSignature .\wsshelly.exe` → `Status: Valid`).

## Notes

- SignPath ne signe que des artefacts produits par un build CI de confiance : les
  builds locaux (`npx tauri build` sur un poste) ne peuvent pas être signés par ce
  service. Les releases signées sont donc celles du workflow GitHub Actions.
- Une fois la signature en place, SmartScreen ne doit plus afficher d'avertissement
  sur les téléchargements de l'exécutable signé.
