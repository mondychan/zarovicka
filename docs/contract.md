# Rozhraní v1

Prefix /api/v1, JSON přímo bez obálky, pole přímo jako pole. Chyba {error:string}. ID jsou čísla kromě API klíčů. Čas je integer Unix UTC sekundy, cena integer haléře. Všechny zápisy s Content-Type application/json a tělem (i prázdné {}), web posílá X-Zarovicka: 1, cookie se posílá same-origin. Každý úspěch HTTP 200.

- GET /status -> {initialized:bool,authenticated:bool,now:number}
- POST /setup {token,password,settings:Settings,customer?:CustomerInput} -> {ok:true}, automatické přihlášení
- POST /unlock {password}, POST /lock {}, POST /touch {} -> {ok:true}
- GET /events SSE onmessage data "change" (obnovit data) nebo "locked"
- GET /keys -> [{id:string,name,scopes:string[],created_at}], POST /keys {name,scopes:["read","write","correct"]} (libovolná neprázdná podmnožina) -> {token:string,id:string}, DELETE /keys/{id} -> {ok:true}
- GET /settings, PATCH /settings (částečný objekt) -> Settings {name,ico,address,timezone,last_customer_id:number|null}. Při setup volitelné ico,address,last_customer_id.
- GET /customers vrací VŠECHNY jako Customer[] {id,name,ico,address,rate,archived:bool}. POST /customers {name,ico?,address?,rate}, PATCH /customers/{id} částečně včetně archived -> Customer
- GET /timers -> Entry[]. POST /timers {customer_id,note?}, PATCH /timers/{id} {note}, POST /timers/{id}/stop {note?} -> Entry
- Entry {id,customer_id,customer_name,start,end:number|null,note,rate,cancelled:bool,version:number}
- GET /entries?month=YYYY-MM&customer_id=1&q=...&limit=100&offset=0 všechny filtry volitelné, zahrnuje storna, pouze uzavřené, řadit od nejnovější -> Entry[]
- POST /entries {customer_id,start,end,note?,rate?}, PATCH /entries/{id} {version,...částečný vstup}, POST /entries/{id}/cancel {version} -> Entry
- GET /entries/{id}/revisions -> [{at:number,actor:string,entry:Entry}] (předchozí hodnoty)
- GET /reports/monthly?month=YYYY-MM&customer_id=1&prices=true -> {month,customer:Customer|null,settings:Settings,rows:ReportRow[],seconds,minutes,amount,incomplete:bool}. Bez customer_id pro dashboard souhrn všech. ReportRow je Entry se zkrácenými start/end a navíc {seconds,minutes,amount}. prices=false odstraní rate a amount. GET stejné s příponou .pdf nebo .csv vyžaduje customer_id. Volitelný summary=true pro dashboard bez rows.
