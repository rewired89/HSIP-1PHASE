@echo off
set HSIP_IDENTITY_ADDR=127.0.0.1:9200
start "" "%ProgramFiles%\HSIP\hsip-cli.exe" identity-serve
timeout /t 1 >nul
start "" http://127.0.0.1:9200/demo
