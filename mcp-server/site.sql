-- A single PostgreSQL snapshot for the generator, PDF and MCP. No subscriber tables.
SELECT
  (SELECT row_to_json(m) FROM site_meta m WHERE id = 1) AS meta,
  (SELECT coalesce(json_agg(paragraph ORDER BY sort_order),'[]') FROM author_bio) AS bio,
  (SELECT coalesce(json_agg(text ORDER BY sort_order),'[]') FROM format_items) AS format,
  (SELECT coalesce(json_agg(c ORDER BY sort_order, slug),'[]') FROM courses c) AS courses,
  (SELECT coalesce(json_agg(l ORDER BY lesson_index),'[]') FROM lessons l) AS lessons,
  (SELECT coalesce(json_agg(i ORDER BY group_type, sort_order),'[]') FROM initiations i) AS initiations,
  (SELECT coalesce(json_agg(p ORDER BY sort_order),'[]') FROM daily_practices p) AS practices,
  (SELECT coalesce(json_agg(json_build_object('question',question,'answer',answer) ORDER BY sort_order),'[]') FROM faq_items) AS faq,
  (SELECT coalesce(json_object_agg(old_slug, new_slug ORDER BY old_slug),'{}') FROM legacy_redirects WHERE entity_type='lesson') AS lesson_redirects,
  (SELECT coalesce(json_object_agg(old_slug, new_slug ORDER BY old_slug),'{}') FROM legacy_redirects WHERE entity_type='initiation') AS initiation_redirects,
  (SELECT coalesce(json_agg(g ORDER BY lesson_slug),'[]') FROM lesson_guides g) AS lesson_guides,
  (SELECT coalesce(json_agg(g ORDER BY initiation_slug),'[]') FROM initiation_guides g) AS initiation_guides,
  (SELECT coalesce(json_agg(g ORDER BY practice_slug),'[]') FROM practice_guides g) AS practice_guides,
  (SELECT row_to_json(a) FROM author_profile a WHERE id = 1) AS profile,
  (SELECT coalesce(json_agg(t ORDER BY id),'[]') FROM testimonials t) AS reviews,
  (SELECT coalesce(json_agg(l ORDER BY course_slug, lesson_number),'[]') FROM extra_course_lessons l) AS extra_lessons,
  (SELECT coalesce(json_object_agg(course_slug, payload_json ORDER BY course_slug),'{}') FROM course_extras) AS extras,
  (SELECT coalesce(json_agg(a ORDER BY sort_order),'[]') FROM articles a) AS articles,
  (SELECT coalesce(json_object_agg(name, payload),'{}') FROM site_sections) AS sections,
  (SELECT coalesce(json_object_agg(section, labels),'{}') FROM (
     SELECT section, json_object_agg(key, value) AS labels FROM site_copy
     WHERE section <> 'bot' GROUP BY section
  ) grouped) AS copy
