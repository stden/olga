import { randomUUID } from 'node:crypto';
import pg from 'pg';

/** One disposable schema per test, also used by connections opened in child processes. */
export async function createTestSchema(t) {
  if (!process.env.TEST_DATABASE_URL) throw new Error('Set TEST_DATABASE_URL to a dedicated PostgreSQL test database');
  const schema = 'olga_test_' + randomUUID().replaceAll('-', '');
  const url = new URL(process.env.TEST_DATABASE_URL);
  url.searchParams.set('options', `-csearch_path=${schema}`);
  const client = new pg.Client({ connectionString: url.href });
  await client.connect();
  t.after(async () => {
    try {
      await client.query('ROLLBACK');
      await client.query(`DROP SCHEMA IF EXISTS ${schema} CASCADE`);
    } finally {
      await client.end();
    }
  });
  await client.query(`CREATE SCHEMA ${schema}`);
  return { client, url: url.href };
}
