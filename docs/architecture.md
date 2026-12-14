# Architektura

Vite zkompiluje TypeScript a místní fonty. RustEmbed vloží výstup do jednoho produkčního programu. Axum poskytuje web a API. Výpočet času je na serveru, otevřený prohlížeč překresluje časovač lokálně a pomocí SSE dostává oznámení o změnách.

Modul api ověřuje relace a oprávnění, drží zámek pro CLI a obaluje pracovní operace transakcí. Modul vault zajišťuje obálky klíčů, SQLCipher a atomické zveřejnění nové databáze. Doména ukládá UTC sekundy, historii sazeb a revize. Reporty čtou jeden společný výpočet a vznikají v paměti.

Schéma verze 1 tvoří migrace 001.sql a security.sql. Před přidáním nové verze otestujte upgrade z předchozí šifrované zálohy, odmítnutí nepodporované verze a návrat na původní obraz.
