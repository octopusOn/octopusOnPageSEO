<?php

namespace Database\Seeders;

use App\Cms\Blocks;
use App\Cms\Paths;
use App\Enums\PublishStatus;
use App\Models\Language;
use App\Models\Page;
use Illuminate\Database\Seeder;
use Illuminate\Support\Facades\DB;

/**
 * The free SEO tools' pages (ADR 0088): the "Free SEO tools" category and one page for each
 * tool (tools/<key>.json, a page as content.json has them, with `key` and the `parent`'s key).
 * A page whose key is already there is skipped, so edits made in the admin are never
 * overwritten. New pages arrive as drafts in every language the site has: publish them in the
 * admin once the tools are switched on. Runs from its migration on existing sites and from
 * DatabaseSeeder on new ones.
 */
class ToolSeeder extends Seeder
{
    public function run(): void
    {
        $languages = Language::query()->pluck('code')->all();
        if ($languages === []) {
            return;
        }
        $pages = array_map(
            fn (string $file) => json_decode((string) file_get_contents($file), true, flags: JSON_THROW_ON_ERROR),
            glob(__DIR__.'/tools/*.json') ?: [],
        );
        // The category first, then its pages in their order.
        usort($pages, fn (array $a, array $b) => [isset($a['parent']), $a['position'] ?? 0] <=> [isset($b['parent']), $b['position'] ?? 0]);
        foreach ($pages as $data) {
            if (Page::query()->where('key', $data['key'])->exists()) {
                continue;
            }
            $parent = isset($data['parent']) ? Page::query()->where('key', $data['parent'])->first() : null;
            if (isset($data['parent']) && ! $parent) {
                continue;
            }
            DB::transaction(function () use ($data, $languages, $parent) {
                if ($parent) {
                    $position = (int) $parent->children()->max('position') + 1;
                } else {
                    // A top-level page goes after the others; the footer lists it under its column.
                    $position = (int) Page::query()->whereNull('parent_id')->max('position') + 1;
                }
                $page = Page::query()->create([
                    'parent_id' => $parent?->id,
                    'type' => $data['type'],
                    'key' => $data['key'],
                    'product' => null,
                    'icon' => $data['icon'],
                    'position' => $position,
                    'in_header' => $data['in_header'] ?? false,
                    'footer_column' => $data['footer_column'] ?? null,
                ]);
                foreach ($data['translations'] as $locale => $t) {
                    if (! in_array($locale, $languages, true)) {
                        continue;
                    }
                    $translation = $page->translations()->make(['locale' => $locale]);
                    $translation->setRelation('page', $page);
                    Paths::save($translation, [
                        'slug' => $t['slug'],
                        'title' => $t['title'],
                        'nav_title' => $t['nav_title'] ?? null,
                        'excerpt' => $t['excerpt'] ?? null,
                        'seo_title' => $t['seo_title'] ?? null,
                        'seo_description' => $t['seo_description'] ?? null,
                        'blocks' => Blocks::clean($t['blocks']),
                        'status' => PublishStatus::Draft,
                        'published_at' => null,
                    ]);
                }
            });
            $this->command?->info("Araç sayfası taslak olarak eklendi: {$data['key']}");
        }
    }
}
