-- Independent PostgreSQL numeric check for the Rust money and quote routines.
-- The harness loads the same pinned currency exponent list as the application.
CREATE TEMP TABLE minor_units(code text PRIMARY KEY, exponent int NOT NULL CHECK(exponent BETWEEN 0 AND 8));

-- Scale numerator or denominator to twelve digits before integer division.
-- Avoid a preliminary division that rounds a midpoint in the wrong direction.
CREATE FUNCTION pg_temp.ratio_12(n numeric,d numeric) RETURNS numeric
 LANGUAGE plpgsql IMMUTABLE STRICT AS $$
DECLARE scale int:=0;
BEGIN
 IF n<=0 OR d<=0 THEN RAISE EXCEPTION 'invalid FX ratio'; END IF;
 WHILE n<100000000000*d LOOP n:=n*10; scale:=scale+1; END LOOP;
 WHILE n>=1000000000000*d LOOP d:=d*10; scale:=scale-1; END LOOP;
 RETURN div(2*n+d,2*d)*('1e'||(-scale)::text)::numeric;
END $$;

CREATE FUNCTION pg_temp.rate_factor(native text,base text,day_of date,v jsonb,implied boolean,base_value bigint)
 RETURNS numeric LANGUAGE plpgsql STABLE AS $$
DECLARE source text:=v->>'fxRateSource'; quoted date:=(v->>'fxRateDate')::date;
        r numeric; shift numeric; f record; t record;
BEGIN
 SELECT ('1e'||(b.exponent-a.exponent)::text)::numeric INTO shift
 FROM minor_units a CROSS JOIN minor_units b WHERE a.code=native AND b.code=base;
 IF shift IS NULL OR length(v->>'fxRate')>128 OR v->>'fxRate' !~ '^[0-9]+([.][0-9]+)?$'
   OR (v->>'fxRateDate')::timestamp::time<>'00:00' OR quoted>day_of
 THEN RAISE EXCEPTION 'FX reconciliation requires supported currencies and a dated decimal rate'; END IF;
 r:=(v->>'fxRate')::numeric;
 IF r<=0 OR (source='identity')<>(native=base) OR (source='identity' AND r<>1)
    OR source NOT IN ('identity','manual','market','implied') OR (source='implied')<>implied
 THEN RAISE EXCEPTION 'FX reconciliation source mismatch'; END IF;
 IF source='market' THEN
   SELECT day::date AS on_day,(payload::jsonb->>'rate')::numeric AS price INTO f FROM daily_rates
   WHERE code=native AND day::date BETWEEN day_of-6 AND day_of ORDER BY day DESC LIMIT 1;
   SELECT day::date AS on_day,(payload::jsonb->>'rate')::numeric AS price INTO t FROM daily_rates
   WHERE code=base AND day::date BETWEEN day_of-6 AND day_of ORDER BY day DESC LIMIT 1;
   IF f.price IS NULL OR t.price IS NULL OR least(f.on_day,t.on_day)<>quoted OR pg_temp.ratio_12(t.price,f.price)<>r
   THEN RAISE EXCEPTION 'FX reconciliation lacks matching daily quotes'; END IF;
 ELSIF implied THEN
   IF quoted<>day_of OR base_value=0 OR r<>pg_temp.ratio_12(abs(base_value),abs((v->>'amountMinor')::numeric)*shift)
   THEN RAISE EXCEPTION 'FX reconciliation implied rate mismatch'; END IF;
 END IF;
 RETURN r*shift;
END $$;

CREATE FUNCTION pg_temp.verify_financial() RETURNS void LANGUAGE plpgsql AS $$
DECLARE item record; multiplier numeric; native bigint; expected bigint; converted bigint; prior numeric;
        choices jsonb; l jsonb; largest uuid; is_implied boolean; peer record;
BEGIN
 IF EXISTS(SELECT FROM daily_rates r WHERE payload::jsonb->>'id' IS DISTINCT FROM id::text
    OR payload::jsonb->>'currencyCode' IS DISTINCT FROM code OR payload::jsonb->>'provider'<>'currencyapi'
    OR payload::jsonb->>'rateDate' IS DISTINCT FROM day||'T00:00:00Z'
    OR NOT EXISTS(SELECT FROM minor_units u WHERE u.code=r.code)
    OR length(payload::jsonb->>'rate')>128 OR payload::jsonb->>'rate' !~ '^[0-9]+([.][0-9]+)?$'
    OR (payload::jsonb->>'rate')::numeric<=0 OR (code='USD' AND (payload::jsonb->>'rate')::numeric<>1))
 THEN RAISE EXCEPTION 'invalid daily rate'; END IF;
 IF EXISTS(SELECT FROM institutions WHERE payload::jsonb->>'id' IS DISTINCT FROM id::text
    OR payload::jsonb->>'slug' IS DISTINCT FROM slug OR trim(slug)='' OR trim(payload::jsonb->>'name')='')
 OR EXISTS(SELECT FROM institution_locations WHERE payload::jsonb->>'id' IS DISTINCT FROM id::text
    OR payload::jsonb->>'institutionId' IS DISTINCT FROM institution_id::text
    OR payload::jsonb->>'locationCode' IS DISTINCT FROM code OR code !~ '^([A-Z]{2}|GLOBAL)$')
 OR EXISTS(SELECT FROM domain_rows a WHERE target='account' AND v->>'institutionId' IS NOT NULL AND NOT EXISTS(
    SELECT FROM institutions WHERE id=(a.v->>'institutionId')::uuid))
 THEN RAISE EXCEPTION 'invalid institution reference'; END IF;
 IF EXISTS(SELECT FROM domain_rows a WHERE target='account' AND NOT EXISTS(
     SELECT FROM minor_units u WHERE u.code=a.v->>'currencyCode'))
 THEN RAISE EXCEPTION 'FX reconciliation unsupported account currency'; END IF;

 FOR item IN SELECT t.*,a.v->>'currencyCode' AS currency,b.details::jsonb->>'baseCurrencyCode' AS base
    FROM domain_rows t JOIN books b ON b.id=t.book_id LEFT JOIN domain_rows a ON a.target='account'
     AND a.id=(t.v->>'accountId')::uuid AND a.book_id=t.book_id WHERE t.target='transaction' LOOP
    native:=(item.v->>'amountMinor')::bigint;
    expected:=(item.v->>'baseAmountMinor')::bigint;
    is_implied:=false;
    IF item.v->>'transferId' IS NOT NULL THEN
       SELECT t.v,a.v->>'currencyCode' AS currency INTO STRICT peer FROM domain_rows t JOIN domain_rows a
        ON a.target='account' AND a.id=(t.v->>'accountId')::uuid AND a.book_id=t.book_id
        WHERE t.book_id=item.book_id AND t.target='transaction' AND t.id<>item.id
        AND t.v->>'transferId'=item.v->>'transferId';
       IF item.v->>'date'<>peer.v->>'date' OR jsonb_array_length(item.v->'lines')<>1
          OR (peer.currency=item.currency AND (peer.v->>'amountMinor')::bigint<>-native)
          OR (native<0)<>(expected<0) OR expected=0
       THEN RAISE EXCEPTION 'FX reconciliation transfer mismatch'; END IF;
       is_implied:=item.currency<>item.base AND (native>0 OR peer.currency=item.base);
    END IF;
    multiplier:=pg_temp.rate_factor(item.currency,item.base,(item.v->>'date')::date,item.v,is_implied,expected);
    IF NOT is_implied AND round(native*multiplier)<>expected
    THEN RAISE EXCEPTION 'FX reconciliation transaction amount mismatch'; END IF;
    choices:=item.v->'lines';
    SELECT (part->>'id')::uuid INTO largest FROM jsonb_array_elements(choices) part
       ORDER BY abs((part->>'amountMinor')::bigint) DESC,(part->>'sortOrder')::int LIMIT 1;
    SELECT sum(round((part->>'amountMinor')::numeric*multiplier)) INTO prior FROM jsonb_array_elements(choices) part;
    FOR l IN SELECT * FROM jsonb_array_elements(choices) LOOP
       converted:=round((l->>'amountMinor')::numeric*multiplier);
       IF abs(converted)>9007199254740991 OR (l->>'baseAmountMinor')::numeric IS DISTINCT FROM
           converted+(CASE WHEN (l->>'id')::uuid=largest THEN expected-prior ELSE 0 END)
       THEN RAISE EXCEPTION 'FX reconciliation split residue mismatch'; END IF;
    END LOOP;
 END LOOP;

 FOR item IN SELECT parts.line AS line,j.v,b.details::jsonb->>'baseCurrencyCode' AS base,c.v->>'currencyCode' AS fixed
   FROM domain_rows j JOIN books b ON b.id=j.book_id CROSS JOIN LATERAL jsonb_array_elements(j.v->'lines') parts(line)
   LEFT JOIN domain_rows c ON c.target='chart' AND c.book_id=j.book_id AND c.id=(parts.line->>'ledgerAccountId')::uuid
   WHERE j.target='journal' LOOP
   l:=item.line;
   multiplier:=pg_temp.rate_factor(l->>'currencyCode',item.base,(item.v->>'date')::date,l,false,0);
   IF item.fixed<>l->>'currencyCode' OR round((l->>'debitMinor')::numeric*multiplier)<>(l->>'baseDebitMinor')::numeric
      OR round((l->>'creditMinor')::numeric*multiplier)<>(l->>'baseCreditMinor')::numeric
   THEN RAISE EXCEPTION 'FX reconciliation journal amount mismatch'; END IF;
 END LOOP;
END $$;
