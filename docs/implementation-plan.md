# Vývoj a vydání

1. Při změnách úložiště ověřte nejprve izolovanou inicializaci, otevření oběma typy klíčů a obnovu.
2. Na schéma navazují výpočty a REST API. Testy překryvů, kalendáře, účtování a historie musí projít před změnou exportů.
3. Web a exporty používají společný kontrakt. Spusťte jednotkové a prohlížečové testy a kontrolu obrazů podle README.
4. Po kontrole změn a úspěchu CI sjednoťte verzi Cargo a npm, aktualizujte lock soubory, Compose a changelog. GitHub Release s tagem vX.Y.Z spustí ověření a sestavení obou architektur.
5. Ověřte veřejnou viditelnost balíčku v GHCR, stažení bez přihlášení, oba manifesty a postup obnovy. Při selhání nevydávejte neověřenou verzi jako stabilní.
