<script>
  import AuthorBox from './AuthorBox.svelte';
  import Faq from './Faq.svelte';
  import GuideOffer from './GuideOffer.svelte';
  import Zoom from './Zoom.svelte';

  let { site, page } = $props();
  const copy = $derived(site.copy.components);
  const catalog = $derived(site.catalog);
  const contact = $derived(catalog.contact);
  const profile = $derived(site.authorProfile);
</script>{#snippet transparency(heading, withLinks = false)}{#if profile.transparencyPoints?.length}<section class="related-box">
          <h2>{heading}</h2>
          <ul class="bullet-list">{#each profile.transparencyPoints as point}
            <li>{point}</li>{/each}
          </ul>{#if withLinks}
          <div class="related-links">
            <a href="/about/">{copy.aboutMethods}</a>
            <a href="/faq/">{site.pages.faq.breadcrumb}</a>
          </div>{/if}
        </section>{/if}{/snippet}{#if page.kind === 'start'}<article class="detail-card">
        <header class="detail-header">
          <div class="detail-meta"><span class="lesson-badge">{copy.startBadge}</span></div>
          <h1>{site.pages.start.breadcrumb}</h1>
          <p class="card-summary">{copy.startIntro}</p>
        </header>
        <ol class="step-list">
          <li><strong>{copy.meetAuthor}</strong> {copy.introductoryLesson} <a href="/lessons/{site.lessonsByHtmlId['telo-mudraya-sistema'].slug}/">«{site.lessonsByHtmlId['telo-mudraya-sistema'].title}»</a>.</li>
          <li><strong>{copy.tryPractice}</strong> {copy.beginWith} <a href="/practices/{catalog.dailyPractices[0].slug}/">{copy.gratitude}</a> {copy.orPractice} <a href="/practices/{catalog.dailyPractices[4].slug}/#breath-timer">{copy.breathPause}</a>.</li>
          <li><strong>{copy.observe}</strong> {copy.inLesson} <a href="/lessons/{site.lessonsByHtmlId['kontakt-s-soboy'].slug}/">«{site.lessonsByHtmlId['kontakt-s-soboy'].title}»</a> {copy.lessonExercises}</li>
          <li><strong>{copy.chooseCourse}</strong> <a href="/courses/">{copy.comparePrograms}</a> {copy.programFormat}</li>
        </ol>
        <p>{copy.readArticles} <a href="/articles/">{copy.articleLink}</a>.</p>
        <div class="detail-actions">
          <a class="btn btn-primary" href="/courses/">{copy.pickCourse}</a>
          <a class="btn btn-secondary" href="/#daily">{copy.practicesGuide}</a>
        </div>
      </article>
      <Zoom {site} />
      <section class="panel" id="body-quiz" data-body-quiz data-clarity-mask="true">
        <p class="section-kicker">{copy.quizBadge}</p>
        <h2>{copy.quizQuestion}</h2>
        <p class="card-summary">{copy.quizPrompt} <a href="/test-sistemy-tela/">{copy.quizLink}</a>.</p>
      </section>{:else if page.kind === 'test-sistemy-tela'}<article class="detail-card">
        <header class="detail-header">
          <div class="detail-meta"><span class="lesson-badge">{copy.quizBadge}</span></div>
          <h1>{copy.quizTitle}</h1>
          <p class="card-summary">{copy.quizIntro}</p>
        </header>
        <section class="panel" id="body-quiz" data-body-quiz data-clarity-mask="true">
          <p class="section-kicker">{copy.diagnostics}</p>
          <h2>{copy.chooseAnswers}</h2>
          <p class="card-summary">{copy.quizResult}</p>
        </section>
        <section class="related-box">
          <h2>{copy.sevenSystems}</h2>
          <p class="panel-intro">{copy.systemsSummary}:</p>
          <div class="hub-grid">{#each site.quiz.systemOrder.map(key => site.quiz.systems[key]) as system, i}
        {i === 0 ? '    ' : ''}<article class="hub-card">
          <span class="lesson-badge">{system.badge}</span>
          <h3>{system.name}</h3>
          <p>{system.signal}</p>
          <div class="related-links">
            <a href={system.lessonUrl}>{system.lessonLabel}</a>
            <a href={system.initUrl}>{system.initLabel}</a>
            <a href={system.practiceUrl}>{system.practiceLabel}</a>
          </div>
        </article>{/each}
          </div>
        </section>
        <GuideOffer {site} />
        <Faq items={site.testFaq} heading={copy.quizFaq} />
        <AuthorBox {site} />
        <div class="detail-actions">
          <a class="btn btn-primary" href="/courses/">{copy.compareCourses}</a>
          <a class="btn btn-secondary" href="/practices/bystryy-vozvrat-v-balans/">{copy.breathTimer}</a>
        </div>
      </article>{:else if page.kind === 'about'}<article class="detail-card">
        <header class="detail-header">
          <div class="detail-meta"><span class="lesson-badge">{profile.jobTitle || site.pages.about.breadcrumb}</span></div>
          <h1>{site.copy.author.name}</h1>
        </header>
        {#if profile.authorPhoto}<img src={profile.authorPhoto} width="640" height="640" alt={profile.authorPhotoAlt} loading="eager" />{/if}
        <section class="details-body">
          <h2>{copy.personalExperience}</h2>{#each catalog.author.bio as paragraph, i}
        {i === 0 ? '  ' : ''}<p>{paragraph}</p>{/each}
          <blockquote class="author-quote">
            {catalog.author.quote}
            <footer>{catalog.author.quoteAuthor}</footer>
          </blockquote>
        </section>
        {#if profile.methodology?.length}<section class="related-box">
          <h2>{copy.methodology}</h2>
          <ul class="bullet-list">{#each profile.methodology as method}
            <li><strong>{method.title}:</strong> {method.text}</li>{/each}
          </ul>
        </section>{/if}
        <section class="related-box">
          <h2>{copy.publications}</h2>
          <ul class="bullet-list">
            <li><strong>{copy.officialTelegram}:</strong> <a href={contact.telegramUrl} target="_blank" rel="noopener noreferrer">{contact.telegramHandle}</a> — {copy.telegramSummary}</li>
            <li><a href="/#guide">{copy.dailyPracticesGuide}</a>.</li>
            <li><strong>{copy.fasciaArticle}:</strong> <a href="/lessons/fastsii-i-slepye-zony/">{copy.fasciaLesson}</a>.</li>
            <li><strong>{copy.breathPractice}:</strong> <a href="/practices/bystryy-vozvrat-v-balans/">{copy.breathRhythms}</a> {copy.and} <a href="/lessons/nervnaya-sistema/">{copy.nervousSystem}</a>.</li>
            <li><strong>{copy.authorCourses}:</strong> <a href="/courses/cherez-telo/">«{site.courses['cherez-telo'].title}»</a> {copy.and} <a href="/courses/cherez-otnosheniya/">«{site.courses['cherez-otnosheniya'].title}»</a>.</li>
          </ul>
        </section>
        {@render transparency(copy.transparency)}
        {#if profile.editorialPolicy}<section class="details-body">
          <h2>{copy.editorialPolicy}</h2>
          <p>{profile.editorialPolicy}</p>
          <p class="card-summary">{copy.pageUpdated}: {site.date}.</p>
          <div class="related-links">
            <a href="/faq/">{copy.courseFaq}</a>
            <a href="/contact/">{copy.contacts}</a>
            <a href="/#about">{copy.homeAbout}</a>
            <a href="/humans.txt">{copy.project}</a>
          </div>
        </section>{/if}
        <div class="detail-actions">
          <a class="btn btn-primary" href="/courses/">{copy.viewCourses}</a>
          <a class="btn btn-secondary" href={contact.telegramUrl} target="_blank" rel="noopener noreferrer">{contact.ctaLabel}</a>
        </div>
      </article>{:else if page.kind === 'faq'}<header class="detail-header">
        <div class="detail-meta"><span class="lesson-badge">{copy.faqTitle}</span></div>
        <h1>{copy.courseFaq}</h1>
        <p class="section-note">{copy.faqIntro} <a href="/#faq">{copy.faqLink}</a>).</p>
      </header>
      <div class="faq-list">
        <Faq items={site.faqItems} open />
      </div>{:else if page.kind === 'contact'}<article class="detail-card">
        <header class="detail-header">
          <div class="detail-meta"><span class="lesson-badge">{copy.contacts}</span></div>
          <h1>{copy.contactAuthor}</h1>
          <p class="card-summary">{copy.contactIntro}</p>
        </header>
        <div class="detail-actions">
          <a class="btn btn-primary" href={contact.telegramUrl} target="_blank" rel="noopener noreferrer">{copy.telegramWrite} {contact.telegramHandle}</a>
          <a class="btn btn-secondary" href="/#contact">{copy.bodySignup}</a>
        </div>
        <div class="related-box">
          <h2>{copy.courseAccessHeading}</h2>
          <p>{contact.text}</p>
          <div class="related-links">{#each catalog.courses as course}
            <a href="/courses/{course.slug}/">{course.title}</a>{/each}
          </div>
        </div>
        <Zoom {site} />
        {@render transparency(copy.terms, true)}
      </article>{/if}