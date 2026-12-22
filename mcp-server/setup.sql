-- Provision a new database once with psql as a PostgreSQL administrator.
\set ON_ERROR_STOP on
\getenv editor_password OLGA_EDITOR_PASSWORD
\getenv mcp_password OLGA_MCP_PASSWORD
\getenv bot_password OLGA_BOT_PASSWORD
BEGIN;
CREATE ROLE olga_editor LOGIN PASSWORD :'editor_password';
CREATE ROLE olga_mcp LOGIN PASSWORD :'mcp_password';
CREATE ROLE olga_bot LOGIN PASSWORD :'bot_password';
COMMIT;
CREATE DATABASE olga;
\connect olga
BEGIN;
REVOKE ALL ON DATABASE olga FROM PUBLIC;
GRANT CONNECT ON DATABASE olga TO olga_editor, olga_mcp, olga_bot;
REVOKE ALL ON SCHEMA public FROM PUBLIC;
CREATE SCHEMA catalog AUTHORIZATION olga_editor;
CREATE SCHEMA bot AUTHORIZATION olga_bot;
GRANT USAGE ON SCHEMA catalog TO olga_mcp, olga_bot;
ALTER DEFAULT PRIVILEGES FOR ROLE olga_editor IN SCHEMA catalog GRANT SELECT ON TABLES TO olga_mcp;
ALTER ROLE olga_editor IN DATABASE olga SET search_path = catalog;
ALTER ROLE olga_mcp IN DATABASE olga SET search_path = catalog;
ALTER ROLE olga_mcp IN DATABASE olga SET default_transaction_read_only = on;
ALTER ROLE olga_bot IN DATABASE olga SET search_path = bot, catalog;
COMMIT;
