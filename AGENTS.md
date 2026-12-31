# Fedra Music - instrucoes para agentes

## Regra permanente: publicar toda atualizacao automaticamente

O dono do repositorio pediu que cada atualizacao do app seja publicada sem pedir confirmacao:
buildar o exe, commitar, enviar para o GitHub e criar a release com o exe anexado.

Nao perguntar "posso subir?" nem esperar autorizacao. So interromper se a autenticacao do GitHub
estiver expirada ou se algo falhar de forma que exija uma decisao do dono.

## Fluxo de atualizacao

1. Fazer as mudancas no codigo em `main.py` / `fedra/` / `assets/`.
2. Rodar os testes cabiveis (compilar, smoke test de UI e audio).
3. Publicar:

   ```powershell
   powershell -NoProfile -ExecutionPolicy Bypass -File .\release.ps1 -Version X.Y.Z -Python "C:\Users\Vitor\AppData\Local\Programs\Python\Python312\python.exe"
   ```

   O `release.ps1` atualiza `__version__` em `fedra\__init__.py`, rebuilda `dist\FedraMusic.exe` via `build.ps1`,
   roda `FedraMusic.exe --selftest`, commita (`release vX.Y.Z`), envia branch e tag `vX.Y.Z` e cria a release em `escautis/Lumen` com `FedraMusic.exe` anexado.

4. Responder com links do repo, da release e do download direto, mais o que mudou.

## Regras de versionamento e repositorio

- Semver `X.Y.Z`: correcao/ajuste visual sobe Z, recurso novo sobe Y, mudanca grande sobe X.
- O repositorio e publico: `escautis/Lumen`, branch `main`.
- Nunca commitar `dist/`, `build/` ou `*.spec`; o exe vai somente como asset da release.
- O executavel de teste final fica em `dist\FedraMusic.exe` (ignorado pelo git).
- `README.md` deve refletir recursos novos e atalhos.

## Ambiente desta maquina

- Python 3.12: `C:\Users\Vitor\AppData\Local\Programs\Python\Python312\python.exe`
- git: `C:\Program Files\Git\cmd\git.exe`
- gh: `C:\Program Files\GitHub CLI\gh.exe`
