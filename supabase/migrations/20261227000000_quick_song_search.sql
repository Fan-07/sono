-- Finding songs by their words, the popular ones first. Comparing spellings (trigrams)
-- across hundreds of thousands of songs took five seconds or more; this takes milliseconds.
create index if not exists catalog_tracks_words_top on public.catalog_tracks using gin (to_tsvector('simple', search_key)) where listens >= 20000;
create index if not exists catalog_tracks_words_rest on public.catalog_tracks using gin (to_tsvector('simple', search_key)) where listens < 20000;
-- typos are only looked for among the best-known songs
create index if not exists catalog_tracks_trgm_top on public.catalog_tracks using gin (search_key extensions.gin_trgm_ops) where listens >= 100000;

create or replace function public.sono_search_tracks(q text, max int default 30)
returns setof public.catalog_tracks
language plpgsql stable
set search_path = ''
as $$
declare
  k text := public.sono_fold(q);
  words tsquery;
  n int := 0;
  m int := 0;
begin
  if k = '' then return; end if;
  -- every word has to be there; the last may still be half typed
  select to_tsquery('simple', string_agg(case when i = c and length(w) >= 3 then w || ':*' else w end, ' & ' order by i)) into words
    from (select w, i, count(*) over () c from unnest(string_to_array(k, ' ')) with ordinality as x(w, i)) y;
  return query select t.* from public.catalog_tracks t
    where t.listens >= 20000 and to_tsvector('simple', t.search_key) @@ words
    order by (t.search_key like k || ' %') desc, t.listens desc limit max;
  get diagnostics n = row_count;
  if n < max then
    return query select t.* from public.catalog_tracks t
      where t.listens < 20000 and to_tsvector('simple', t.search_key) @@ words
      order by (t.search_key like k || ' %') desc, t.listens desc limit max - n;
    get diagnostics m = row_count;
  end if;
  if n + m = 0 and length(k) >= 4 then
    return query select t.* from public.catalog_tracks t
      where t.listens >= 100000 and t.search_key operator(extensions.%) k
      order by extensions.similarity(t.search_key, k) desc, t.listens desc limit max;
  end if;
end
$$;
