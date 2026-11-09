<?php

use Database\Seeders\ToolSeeder;
use Illuminate\Database\Migrations\Migration;

/**
 * The free SEO tools' pages (database/seeders/tools/, ADR 0088), as drafts: the "Free SEO tools"
 * category with the keyword, backlink, traffic and SERP checkers.
 */
return new class extends Migration
{
    public function up(): void
    {
        (new ToolSeeder)->run();
    }

    public function down(): void
    {
        // The pages may have been edited and published since; they are removed in the admin.
    }
};
