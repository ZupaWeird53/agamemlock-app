@echo off
powershell -NoProfile -ExecutionPolicy Bypass -File %1:\setup.ps1 -From %1:\ > C:\setup.log 2>&1
