# Lumen - instrucoes para agentes

## Regra permanente: publicar toda atualizacao automaticamente

O dono do repositorio pediu que cada atualizacao do app seja publicada sem pedir confirmacao:
buildar o exe, commitar, enviar para o GitHub e criar a release com o exe anexado.

Nao perguntar "posso subir?" nem esperar autorizacao. So interromper se a autenticacao do GitHub
estiver expirada ou se algo falhar de forma que exija uma decisao do dono.

## Fluxo de atualizacao

1. Fazer as mudancas no codigo em `main.py` / `lumen/` / `assets/` / `tools/`.
2. Rodar os testes cabiveis (compilar, smoke test, testar audio se possivel).
3. Publicar:

   ```powershell
   powershell -NoProfile -ExecutionPolicy Bypass -File .\release.ps1 -Version X.Y.Z -Python "C:\Users\Vitor\AppData\Local\Programs\Python\Python312\python.exe"
   ```

   O build roda em pasta temporaria, entao funciona mesmo com o `dist\Lumen.exe` aberto pelo dono
   (nesse caso o exe novo fica em `dist\Lumen-X.Y.Z.exe`; a release recebe o exe novo do mesmo jeito).

   O `release.ps1` faz tudo:
   - atualiza `__version__` em `lumen\__init__.py`
   - rebuilda `dist\Lumen.exe` via `build.ps1` (onefile, windowed, icone)
   - roda o selftest do exe (`Lumen.exe --selftest`) para confirmar o backend de audio
   - commita (`release vX.Y.Z`), envia a branch e a tag `vX.Y.Z`
   - cria a release `vX.Y.Z` em `escautis/Lumen` com `Lumen.exe` anexado
   - imprime URL da release e SHA-256

   Opcional: `-Notes "texto"` ou `-NotesFile caminho.md` para notas customizadas.

4. Responder com links do repo, da release e do download direto, mais o que mudou.

## Regras de versionamento e repositorio

- Semver `X.Y.Z`: correcao/ajuste visual sobe Z, recurso novo sobe Y, mudanca grande sobe X.
- O repositorio e publico: `escautis/Lumen`, branch `main`.
- Nunca commitar `dist/`, `build/` ou `*.spec`; o exe vai somente como asset da release.
- O executavel de teste final fica em `dist\Lumen.exe` (ignorado pelo git).
- `README.md` deve refletir recursos novos e atalhos.

## Ambiente desta maquina

- Python 3.12: `C:\Users\Vitor\AppData\Local\Programs\Python\Python312\python.exe` (nao esta no PATH)
- git: `C:\Program Files\Git\cmd\git.exe`
- gh: `C:\Program Files\GitHub CLI\gh.exe`
- Se `gh auth status` falhar: `gh auth login --hostname github.com --git-protocol https --web --skip-ssh-key`,
  gerar o codigo de 8 digitos, mostrar ao dono e pedir para autorizar em https://github.com/login/device.
- Build: `powershell -NoProfile -ExecutionPolicy Bypass -File .\build.ps1 -Python "<python>"`
- Icone: `python tools\make_icon.py` (requer Pillow)
