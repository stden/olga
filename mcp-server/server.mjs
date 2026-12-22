import { createServer } from 'node:http';
import { pathToFileURL } from 'node:url';
import {
  findLessonBySubstring,
  getCatalogIndex,
  loadCatalog,
  searchCatalog,
} from './catalog.mjs';
import { loadSiteContentFromDb } from './db.mjs';

// The MCP server runs on its own host, not on the site's domain.
const MCP_URL = 'https://olga.hara.center/mcp';
const SUPPORTED_PROTOCOL_VERSIONS = ['2025-06-18', '2025-03-26', '2024-11-05'];
const DEFAULT_PROTOCOL_VERSION = '2025-03-26';
const MAX_BODY_BYTES = 256 * 1024;
const MAX_BATCH_SIZE = 20;
const { quiz: BODY_QUIZ_DATA, copy: { mcp: COPY } } = await loadSiteContentFromDb();
const TELEGRAM_BOT_URL = BODY_QUIZ_DATA.botUrl;

const READ_ONLY_ANNOTATIONS = {
  readOnlyHint: true,
  destructiveHint: false,
  idempotentHint: true,
  openWorldHint: false,
};

const CORS_HEADERS = {
  'Access-Control-Allow-Origin': '*',
  'Access-Control-Allow-Methods': 'GET, POST, DELETE, OPTIONS',
  'Access-Control-Allow-Headers':
    'Content-Type, Authorization, Accept, Mcp-Session-Id, Mcp-Protocol-Version, Last-Event-Id',
  'Access-Control-Expose-Headers': 'Mcp-Session-Id, Mcp-Protocol-Version',
  'Access-Control-Max-Age': '3600',
};

const JSON_RESPONSE_HEADERS = {
  'Content-Type': 'application/json; charset=utf-8',
  'Cache-Control': 'no-store',
  ...CORS_HEADERS,
};

const NO_CONTENT_HEADERS = {
  ...CORS_HEADERS,
  'Cache-Control': 'no-store',
};

const BODY_SYSTEM_ORDER = BODY_QUIZ_DATA.systemOrder;
const BODY_SYSTEM_PROFILES = BODY_QUIZ_DATA.systems;
const QUIZ_QUESTION_WEIGHTS = BODY_QUIZ_DATA.questionWeights;

function evaluateBodySystemAssessment(safeArgs, origin) {
  const scores = Object.fromEntries(BODY_SYSTEM_ORDER.map((k) => [k, 0]));
  const rawSymptoms = Array.isArray(safeArgs.symptoms)
    ? safeArgs.symptoms.filter((v) => typeof v === 'string').join(' ')
    : typeof safeArgs.symptoms === 'string'
      ? safeArgs.symptoms
      : '';
  const normalized = rawSymptoms.trim().toLowerCase();

  if (normalized) {
    for (const key of BODY_SYSTEM_ORDER) {
      for (const kw of BODY_SYSTEM_PROFILES[key].keywords) {
        if (normalized.includes(kw)) {
          scores[key] += 2;
        }
      }
    }
  }

  if (safeArgs.answers && typeof safeArgs.answers === 'object' && !Array.isArray(safeArgs.answers)) {
    const entries = Object.entries(safeArgs.answers);
    for (let i = 0; i < entries.length; i += 1) {
      const [qKey, val] = entries[i];
      if (typeof val === 'string' && Object.hasOwn(scores, val.trim())) {
        scores[val.trim()] += 3;
      } else if (typeof val === 'number' && Number.isInteger(val) && val >= 0 && val < 4) {
        const match = /^q?([1-6])$/i.exec(qKey);
        const qIdx = match ? Number(match[1]) - 1 : i;
        const weights = QUIZ_QUESTION_WEIGHTS[qIdx]?.[val];
        if (weights) {
          for (const [sysKey, pts] of Object.entries(weights)) {
            scores[sysKey] += pts;
          }
        }
      }
    }
  }

  const ranked = [...BODY_SYSTEM_ORDER].sort((a, b) => scores[b] - scores[a]);
  const hasSignals = scores[ranked[0]] > 0;
  const primaryKey = hasSignals ? ranked[0] : 'nervous';
  const secondaryKey = hasSignals && scores[ranked[1]] > 0 ? ranked[1] : null;
  const primary = BODY_SYSTEM_PROFILES[primaryKey];
  const secondary = secondaryKey ? BODY_SYSTEM_PROFILES[secondaryKey] : null;

  return {
    primary_system: {
      key: primaryKey,
      label: primary.label,
      score: scores[primaryKey],
      focus: primary.focus,
      recommended_lesson_url: `${origin}${primary.lessonUrl}`,
      recommended_initiation_or_course_url: `${origin}${primary.initUrl}`,
      recommended_practice_url: `${origin}${primary.practiceUrl}`,
    },
    secondary_system: secondary
      ? {
          key: secondaryKey,
          label: secondary.label,
          score: scores[secondaryKey],
          recommended_lesson_url: `${origin}${secondary.lessonUrl}`,
        }
      : null,
    scores,
    default_fallback_applied: !hasSignals,
    interactive_test_url: `${origin}/test-sistemy-tela/`,
    telegram_bot_url: TELEGRAM_BOT_URL,
    disclaimer: BODY_QUIZ_DATA.disclaimer,
  };
}

const TOOLS = [
  {
    name: 'get_course_overview',
    title: COPY.overviewTitle,
    description: COPY.overviewDescription,
    inputSchema: {
      type: 'object',
      properties: {},
      additionalProperties: false,
    },
    annotations: READ_ONLY_ANNOTATIONS,
  },
  {
    name: 'list_courses',
    title: COPY.coursesTitle,
    description: COPY.coursesDescription,
    inputSchema: {
      type: 'object',
      properties: {},
      additionalProperties: false,
    },
    annotations: READ_ONLY_ANNOTATIONS,
  },
  {
    name: 'list_lessons',
    title: COPY.lessonsTitle,
    description: COPY.lessonsDescription,
    inputSchema: {
      type: 'object',
      properties: {
        category: {
          type: 'string',
          enum: ['all', 'intro', 'energy', 'systems', 'mind'],
          description: COPY.categoryFilter,
        },
      },
      additionalProperties: false,
    },
    annotations: READ_ONLY_ANNOTATIONS,
  },
  {
    name: 'get_lesson',
    title: COPY.lessonTitle,
    description: COPY.lessonDescription,
    inputSchema: {
      type: 'object',
      properties: {
        lesson: {
          anyOf: [{ type: 'integer', minimum: 0, maximum: 13 }, { type: 'string', minLength: 1 }],
          description: COPY.lessonSelector,
        },
      },
      required: ['lesson'],
      additionalProperties: false,
    },
    annotations: READ_ONLY_ANNOTATIONS,
  },
  {
    name: 'list_initiations',
    title: COPY.initiationsTitle,
    description: COPY.initiationsDescription,
    inputSchema: {
      type: 'object',
      properties: {
        group: {
          type: 'string',
          enum: ['all', 'course', 'space'],
          description: COPY.groupFilter,
        },
      },
      additionalProperties: false,
    },
    annotations: READ_ONLY_ANNOTATIONS,
  },
  {
    name: 'list_daily_practices',
    title: COPY.dailyTitle,
    description: COPY.dailyDescription,
    inputSchema: {
      type: 'object',
      properties: {},
      additionalProperties: false,
    },
    annotations: READ_ONLY_ANNOTATIONS,
  },
  {
    name: 'search_materials',
    title: COPY.searchTitle,
    description: COPY.searchDescription,
    inputSchema: {
      type: 'object',
      properties: {
        query: {
          type: 'string',
          minLength: 1,
          maxLength: 200,
          description: COPY.searchQuery,
        },
        limit: {
          type: 'integer',
          minimum: 1,
          maximum: 30,
          description: COPY.searchLimit,
        },
      },
      required: ['query'],
      additionalProperties: false,
    },
    annotations: READ_ONLY_ANNOTATIONS,
  },
  {
    name: 'get_author_and_contact',
    title: COPY.authorTitle,
    description: COPY.authorDescription,
    inputSchema: {
      type: 'object',
      properties: {},
      additionalProperties: false,
    },
    annotations: READ_ONLY_ANNOTATIONS,
  },
  {
    name: 'search',
    title: COPY.connectorSearchTitle,
    description: COPY.connectorSearchDescription,
    inputSchema: {
      type: 'object',
      properties: {
        query: {
          type: 'string',
          minLength: 1,
          maxLength: 200,
          description: COPY.connectorSearchQuery,
        },
      },
      required: ['query'],
      additionalProperties: false,
    },
    annotations: READ_ONLY_ANNOTATIONS,
  },
  {
    name: 'fetch',
    title: COPY.connectorFetchTitle,
    description: COPY.connectorFetchDescription,
    inputSchema: {
      type: 'object',
      properties: {
        id: {
          type: 'string',
          minLength: 1,
          maxLength: 120,
          description: COPY.connectorFetchId,
        },
      },
      required: ['id'],
      additionalProperties: false,
    },
    annotations: READ_ONLY_ANNOTATIONS,
  },
  {
    name: 'assess_body_system',
    title: COPY.assessmentTitle,
    description: COPY.assessmentDescription,
    inputSchema: {
      type: 'object',
      properties: {
        symptoms: {
          anyOf: [
            { type: 'string', maxLength: 500 },
            { type: 'array', items: { type: 'string', maxLength: 120 }, maxItems: 10 },
          ],
          description: COPY.assessmentSymptoms,
        },
        answers: {
          type: 'object',
          description: COPY.assessmentAnswers,
          additionalProperties: {
            anyOf: [{ type: 'string', maxLength: 32 }, { type: 'integer', minimum: 0, maximum: 3 }],
          },
        },
      },
      additionalProperties: false,
    },
    annotations: READ_ONLY_ANNOTATIONS,
  },
];

const RESOURCES = [
  {
    uri: 'olga://catalog',
    name: COPY.resourceCatalogName,
    description: COPY.resourceCatalogDescription,
    mimeType: 'application/json',
  },
  {
    uri: 'olga://guide',
    name: COPY.resourceGuideName,
    description: COPY.resourceGuideDescription,
    mimeType: 'text/markdown',
  },
];

const PROMPTS = [
  {
    name: 'recommend_practice',
    title: COPY.recommendTitle,
    description: COPY.recommendDescription,
    arguments: [
      {
        name: 'request',
        description: COPY.recommendArgument,
        required: true,
      },
    ],
  },
  {
    name: 'course_guide',
    title: COPY.guideTitle,
    description: COPY.guideDescription,
    arguments: [],
  },
];

const TOOLS_LIST_RESULT_JSON = JSON.stringify({ tools: TOOLS });
const RESOURCES_LIST_RESULT_JSON = JSON.stringify({ resources: RESOURCES });
const PROMPTS_LIST_RESULT_JSON = JSON.stringify({ prompts: PROMPTS });
const MAX_SEARCH_TOOL_CACHE = 256;
const serverCatalogCache = new WeakMap();

function toolResultJson(data) {
  return JSON.stringify({ content: [{ type: 'text', text: JSON.stringify(data) }] });
}

function toolErrorJson(message) {
  return JSON.stringify({ isError: true, content: [{ type: 'text', text: message }] });
}

function promptResultJson(description, template, fields) {
  // A single pass keeps braces and replacement characters in user input literal.
  const text = template.replace(/\{(origin|guide|request|matches|contactUrl|contactHandle)\}/g, (_, key) => fields[key]);
  return JSON.stringify({ description, messages: [{ role: 'user', content: { type: 'text', text } }] });
}

function getServerCatalogCache(catalog) {
  let cached = serverCatalogCache.get(catalog);
  if (cached) return cached;

  const idx = getCatalogIndex(catalog);
  const origin = catalog.site.url;
  const links = {
    interactive_test_url: `${origin}/test-sistemy-tela/`,
    telegram_bot_url: TELEGRAM_BOT_URL,
    mcp_endpoint: MCP_URL,
  };

  const healthBuffer = Buffer.from(
    JSON.stringify({
      status: 'ok',
      service: 'olga-mcp',
      mcp_endpoint: links.mcp_endpoint,
      stats: idx.stats,
    }),
  );
  const healthHeaders = {
    ...JSON_RESPONSE_HEADERS,
    'Content-Length': healthBuffer.length,
  };

  const overview = toolResultJson({
    site: catalog.site,
    courses: catalog.courses,
    stats: { courses: catalog.courses.length, ...idx.stats },
    format: catalog.format,
    author: {
      name: catalog.author.name,
      quote: catalog.author.quote,
      url: catalog.author.url,
    },
    contact: catalog.contact,
    ...links,
  });

  const courses = toolResultJson({
    total: catalog.courses.length,
    url: `${origin}/courses/`,
    courses: catalog.courses,
  });

  const lessonsByCategory = new Map();
  for (const [category, lessons] of idx.lessonsByCategory) {
    lessonsByCategory.set(category, toolResultJson({ category, total: lessons.length, lessons }));
  }

  const lessonById = new Map();
  for (const lesson of catalog.lessons) {
    lessonById.set(lesson.id, toolResultJson(lesson));
  }

  const initiationsByGroup = new Map();
  for (const group of ['all', 'course', 'space']) {
    const payload = { group, url: `${origin}/#initiations` };
    if (group === 'all' || group === 'course') {
      payload.course = catalog.initiations.course;
    }
    if (group === 'all' || group === 'space') {
      payload.spaceIntro = catalog.initiations.spaceIntro;
      payload.space = catalog.initiations.space;
    }
    initiationsByGroup.set(group, toolResultJson(payload));
  }

  const dailyPractices = toolResultJson({
    total: catalog.dailyPractices.length,
    url: `${origin}/#daily`,
    practices: catalog.dailyPractices,
  });

  const authorAndContact = toolResultJson({
    author: catalog.author,
    format: catalog.format,
    contact: catalog.contact,
    ...links,
  });

  const fetchById = new Map();
  const overviewToolRes = toolResultJson(idx.overviewItem);
  fetchById.set('overview', overviewToolRes);
  fetchById.set('site', overviewToolRes);
  for (const [id, item] of idx.entriesById) {
    fetchById.set(id, toolResultJson(item));
  }

  const resourceCatalogJson = JSON.stringify({
    contents: [{ uri: 'olga://catalog', mimeType: 'application/json', text: idx.catalogJson }],
  });
  const resourceGuideJson = JSON.stringify({
    contents: [{ uri: 'olga://guide', mimeType: 'text/markdown', text: idx.guideMarkdown }],
  });
  const courseGuidePromptJson = promptResultJson(
    COPY.guidePromptTitle,
    COPY.guidePrompt,
    { origin, guide: idx.guideMarkdown },
  );

  cached = {
    origin,
    healthBuffer,
    healthHeaders,
    overview,
    courses,
    lessonsByCategory,
    lessonById,
    initiationsByGroup,
    dailyPractices,
    authorAndContact,
    fetchById,
    resourceCatalogJson,
    resourceGuideJson,
    courseGuidePromptJson,
    searchToolJsonCache: new Map(),
  };
  serverCatalogCache.set(catalog, cached);
  return cached;
}

function sendJsonResponse(res, statusCode, body, extraHeaders) {
  const byteLength = Buffer.byteLength(body);
  const headers = extraHeaders
    ? { ...JSON_RESPONSE_HEADERS, 'Content-Length': byteLength, ...extraHeaders }
    : { ...JSON_RESPONSE_HEADERS, 'Content-Length': byteLength };
  res.writeHead(statusCode, headers);
  res.end(body);
}

// Reuse serialized results and encode the client-provided ID for each response.
function jsonRpcResult(id, resultJson) {
  return `{"jsonrpc":"2.0","id":${JSON.stringify(id)},"result":${resultJson}}`;
}

function jsonRpcError(id, code, message) {
  return JSON.stringify({ jsonrpc: '2.0', id: id ?? null, error: { code, message } });
}

function readBodyWithLimit(req, maxBytes) {
  return new Promise((resolve, reject) => {
    const chunks = [];
    let total = 0;
    let settled = false;

    req.on('data', (chunk) => {
      if (settled) return;
      total += chunk.length;
      if (total > maxBytes) {
        settled = true;
        const err = new Error('Payload too large');
        err.code = 'PAYLOAD_TOO_LARGE';
        reject(err);
        req.destroy();
        return;
      }
      chunks.push(chunk);
    });
    req.on('end', () => {
      if (settled) return;
      settled = true;
      if (chunks.length === 0) {
        resolve('');
      } else if (chunks.length === 1) {
        resolve(chunks[0].toString('utf8'));
      } else {
        resolve(Buffer.concat(chunks, total).toString('utf8'));
      }
    });
    req.on('error', (err) => {
      if (settled) return;
      settled = true;
      reject(err);
    });
  });
}

function resolveLesson(catalog, lessonArg) {
  const index = getCatalogIndex(catalog);
  if (typeof lessonArg === 'number' && Number.isInteger(lessonArg)) {
    return index.lessonsByIndex.get(lessonArg) ?? null;
  }
  const raw = String(lessonArg).trim();
  if (/^\d+$/.test(raw)) {
    const idx = Number.parseInt(raw, 10);
    return index.lessonsByIndex.get(idx) ?? null;
  }
  const lower = raw.toLowerCase();
  const exact =
    index.lessonsById.get(lower) ??
    index.lessonsBySlug.get(lower) ??
    index.lessonsByBadge.get(lower) ??
    index.lessonsByTitle.get(lower);
  if (exact) return exact;
  return findLessonBySubstring(catalog, lower);
}

function searchToolResultJson(catalog, name, args, cache) {
  const query = typeof args.query === 'string' ? args.query.trim() : '';
  if (!query) return toolErrorJson('Missing required argument: query');

  const limit = name === 'search_materials' && Number.isInteger(args.limit)
    ? Math.max(1, Math.min(30, args.limit))
    : 10;
  const cacheKey = `${name}\0${limit}\0${query}`;
  const cached = cache.get(cacheKey);
  if (cached !== undefined) {
    cache.delete(cacheKey);
    cache.set(cacheKey, cached);
    return cached;
  }

  const matches = searchCatalog(catalog, query, limit);
  const result = name === 'search'
    ? { results: matches.map(({ id, title, url }) => ({ id, title, url })) }
    : {
        query,
        total: matches.length,
        results: matches.map(({ id, kind, title, subtitle, url, text, metadata }) => ({
          id, kind, title, subtitle, url, excerpt: text.slice(0, 320), metadata,
        })),
      };
  const json = toolResultJson(result);
  if (cache.size >= MAX_SEARCH_TOOL_CACHE) {
    cache.delete(cache.keys().next().value);
  }
  cache.set(cacheKey, json);
  return json;
}

function executeTool(catalog, name, args) {
  if (args !== undefined && args !== null && (typeof args !== 'object' || Array.isArray(args))) {
    return toolErrorJson('Invalid arguments: expected an object');
  }
  const safeArgs = args ?? {};
  const sc = getServerCatalogCache(catalog);

  switch (name) {
    case 'get_course_overview':
      return sc.overview;

    case 'list_courses':
      return sc.courses;

    case 'list_lessons': {
      const category = typeof safeArgs.category === 'string' ? safeArgs.category : 'all';
      const entry = sc.lessonsByCategory.get(category);
      if (!entry) {
        return toolErrorJson(`Unknown category "${category}". Allowed: all, intro, energy, systems, mind.`);
      }
      return entry;
    }

    case 'get_lesson': {
      if (safeArgs.lesson === undefined || safeArgs.lesson === null || String(safeArgs.lesson).trim() === '') {
        return toolErrorJson('Missing required argument: lesson');
      }
      const found = resolveLesson(catalog, safeArgs.lesson);
      if (!found) {
        return toolErrorJson(`Lesson not found for "${safeArgs.lesson}". Valid indices are 0..${catalog.lessons.length - 1}.`);
      }
      return sc.lessonById.get(found.id);
    }

    case 'list_initiations': {
      const group = typeof safeArgs.group === 'string' ? safeArgs.group : 'all';
      const entry = sc.initiationsByGroup.get(group);
      if (!entry) {
        return toolErrorJson(`Unknown group "${group}". Allowed: all, course, space.`);
      }
      return entry;
    }

    case 'list_daily_practices':
      return sc.dailyPractices;

    case 'search_materials':
    case 'search':
      return searchToolResultJson(catalog, name, safeArgs, sc.searchToolJsonCache);

    case 'get_author_and_contact':
      return sc.authorAndContact;

    case 'fetch': {
      const id = typeof safeArgs.id === 'string' ? safeArgs.id.trim() : '';
      if (!id) {
        return toolErrorJson('Missing required argument: id');
      }
      const entry = sc.fetchById.get(id);
      if (!entry) {
        return toolErrorJson(`Item not found for id "${id}".`);
      }
      return entry;
    }

    case 'assess_body_system':
      return toolResultJson(evaluateBodySystemAssessment(safeArgs, sc.origin));

    default:
      return toolErrorJson(`Unknown tool: ${name}`);
  }
}

function handleJsonRpcMessage(msg, getCatalog) {
  if (!msg || typeof msg !== 'object' || Array.isArray(msg) || msg.jsonrpc !== '2.0' || typeof msg.method !== 'string') {
    return jsonRpcError(msg?.id ?? null, -32600, 'Invalid Request');
  }

  const { id, method, params } = msg;

  // Notifications have no JSON-RPC response.
  if (!Object.hasOwn(msg, 'id') || id == null || method.startsWith('notifications/')) {
    return null;
  }

  switch (method) {
    case 'initialize': {
      const clientVersion = params?.protocolVersion;
      const protocolVersion = SUPPORTED_PROTOCOL_VERSIONS.includes(clientVersion)
        ? clientVersion
        : DEFAULT_PROTOCOL_VERSION;
      return jsonRpcResult(id, JSON.stringify({
        protocolVersion,
        capabilities: {
          tools: { listChanged: false },
          resources: { subscribe: false, listChanged: false },
          prompts: { listChanged: false },
        },
        serverInfo: {
          name: 'olga-hara-center',
          version: '1.0.0',
        },
        instructions: COPY.instructions,
      }));
    }

    case 'ping':
      return jsonRpcResult(id, '{}');

    case 'tools/list':
      return jsonRpcResult(id, TOOLS_LIST_RESULT_JSON);

    case 'tools/call': {
      const toolName = params?.name;
      if (typeof toolName !== 'string' || !toolName) {
        return jsonRpcError(id, -32602, 'Invalid params: missing tool name');
      }
      return jsonRpcResult(id, executeTool(getCatalog(), toolName, params.arguments));
    }

    case 'resources/list':
      return jsonRpcResult(id, RESOURCES_LIST_RESULT_JSON);

    case 'resources/read': {
      const uri = params?.uri;
      if (typeof uri !== 'string' || !uri) {
        return jsonRpcError(id, -32602, 'Invalid params: missing resource uri');
      }
      const cached = getServerCatalogCache(getCatalog());
      if (uri === 'olga://catalog') return jsonRpcResult(id, cached.resourceCatalogJson);
      if (uri === 'olga://guide') return jsonRpcResult(id, cached.resourceGuideJson);
      return jsonRpcError(id, -32002, `Resource not found: ${uri}`);
    }

    case 'prompts/list':
      return jsonRpcResult(id, PROMPTS_LIST_RESULT_JSON);

    case 'prompts/get': {
      const promptName = params?.name;
      const catalog = getCatalog();
      if (promptName === 'recommend_practice') {
        const userReq = typeof params?.arguments?.request === 'string' ? params.arguments.request.trim() : '';
        if (!userReq) {
          return jsonRpcError(id, -32602, 'Invalid params: missing required argument "request"');
        }
        const matches = searchCatalog(catalog, userReq, 5);
        const contextText = matches.length
          ? matches.map((m) => `- ${m.title} (${m.id}): ${m.text.slice(0, 220)}`).join('\n')
          : COPY.noMatches;
        const prompt = promptResultJson(
          COPY.recommendPromptTitle,
          COPY.recommendPrompt,
          {
            request: userReq,
            origin: catalog.site.url,
            matches: contextText,
            contactUrl: catalog.contact.telegramUrl,
            contactHandle: catalog.contact.telegramHandle,
          },
        );
        return jsonRpcResult(id, prompt);
      }
      if (promptName === 'course_guide') {
        return jsonRpcResult(id, getServerCatalogCache(catalog).courseGuidePromptJson);
      }
      return jsonRpcError(id, -32602, `Unknown prompt: ${promptName}`);
    }

    default:
      return jsonRpcError(id, -32601, `Method not found: ${method}`);
  }
}

/**
 * Create an HTTP request handler for the Streamable HTTP MCP server.
 */
export function createMcpHttpHandler(options = {}) {
  const publicUrl = (options.publicUrl ?? process.env.PUBLIC_URL ?? 'http://osancara.com').replace(/\/+$/, '');

  return async function handleRequest(req, res) {
    try {
      const rawUrl = req.url ?? '/';
      let pathname;
      if (rawUrl === '/mcp' || rawUrl === '/mcp/' || rawUrl === '/health' || rawUrl === '/mcp/health') {
        pathname = rawUrl;
      } else {
        const hostHeader = req.headers.host ?? '127.0.0.1:8250';
        pathname = new URL(rawUrl, `http://${hostHeader}`).pathname;
      }
      const method = (req.method ?? 'GET').toUpperCase();

      if (method === 'OPTIONS' && (pathname === '/mcp' || pathname.startsWith('/mcp/'))) {
        res.writeHead(204, NO_CONTENT_HEADERS);
        res.end();
        return;
      }

      if (method === 'GET' && (pathname === '/health' || pathname === '/mcp/health')) {
        const sc = getServerCatalogCache(await loadCatalog(publicUrl));
        res.writeHead(200, sc.healthHeaders);
        res.end(sc.healthBuffer);
        return;
      }

      if (pathname === '/mcp' || pathname === '/mcp/') {
        if (method === 'DELETE') {
          res.writeHead(204, NO_CONTENT_HEADERS);
          res.end();
          return;
        }

        if (method !== 'POST') {
          const message = method === 'GET'
            ? 'Method not allowed in stateless Streamable HTTP MCP mode'
            : `Unsupported HTTP method: ${method}`;
          sendJsonResponse(res, 405, jsonRpcError(null, -32000, message), { Allow: 'POST, DELETE, OPTIONS' });
          return;
        }

        let rawBody;
        try {
          rawBody = await readBodyWithLimit(req, MAX_BODY_BYTES);
        } catch (err) {
          if (err?.code === 'PAYLOAD_TOO_LARGE') {
            sendJsonResponse(res, 413, jsonRpcError(null, -32000, 'Payload too large'));
            return;
          }
          throw err;
        }

        let parsed;
        try {
          parsed = rawBody ? JSON.parse(rawBody) : null;
        } catch {
          sendJsonResponse(res, 400, jsonRpcError(null, -32700, 'Parse error: invalid JSON'));
          return;
        }

        if (!parsed || typeof parsed !== 'object') {
          sendJsonResponse(res, 400, jsonRpcError(null, -32600, 'Invalid Request'));
          return;
        }

        const requestCatalog = await loadCatalog(publicUrl);
        const getCatalog = () => requestCatalog;
        let response;
        if (Array.isArray(parsed)) {
          if (parsed.length === 0) {
            sendJsonResponse(res, 400, jsonRpcError(null, -32600, 'Invalid Request: empty batch'));
            return;
          }
          if (parsed.length > MAX_BATCH_SIZE) {
            sendJsonResponse(
              res,
              400,
              jsonRpcError(null, -32600, `Invalid Request: batch size exceeds ${MAX_BATCH_SIZE}`),
            );
            return;
          }
          const responses = parsed
            .map((item) => handleJsonRpcMessage(item, getCatalog))
            .filter((r) => r !== null);
          response = responses.length ? `[${responses.join(',')}]` : null;
        } else {
          response = handleJsonRpcMessage(parsed, getCatalog);
        }

        if (response === null) {
          res.writeHead(202, NO_CONTENT_HEADERS);
          res.end();
          return;
        }
        sendJsonResponse(res, 200, response);
        return;
      }

      sendJsonResponse(res, 404, JSON.stringify({ error: 'not_found' }));
    } catch (err) {
      console.error('Unhandled MCP request error:', err);
      if (!res.headersSent) {
        sendJsonResponse(res, 500, jsonRpcError(null, -32603, 'Internal server error'));
      }
    }
  };
}

const isMain = process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href;
if (isMain) {
  const host = process.env.HOST ?? '127.0.0.1';
  const port = Number(process.env.PORT ?? 8250);
  const publicUrl = (process.env.PUBLIC_URL ?? 'http://osancara.com').replace(/\/+$/, '');

  // Warm up catalog cache on startup
  const initialCatalog = await loadCatalog(publicUrl);
  const handler = createMcpHttpHandler({ publicUrl });
  const server = createServer({ noDelay: true }, handler);
  server.keepAliveTimeout = 65_000;
  server.headersTimeout = 66_000;

  server.listen(port, host, () => {
    console.log(
      `olga-mcp listening on http://${host}:${port} (public: ${MCP_URL}, lessons: ${initialCatalog.lessons.length})`,
    );
  });

  const shutdown = (signal) => {
    console.log(`Received ${signal}, shutting down olga-mcp...`);
    server.close(() => process.exit(0));
  };
  process.on('SIGTERM', () => shutdown('SIGTERM'));
  process.on('SIGINT', () => shutdown('SIGINT'));
}
