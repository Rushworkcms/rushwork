-- A file can be named only in a private field. To see that, delivery opens the entries that name it.
-- It reads their published documents already.
grant select (entry_id) on published_media to rushwork_delivery;
