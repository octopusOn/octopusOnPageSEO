<?php

use Database\Seeders\ProgramSeeder;
use Illuminate\Database\Migrations\Migration;

/**
 * Adds the OctopusOn macOS Suite program pages (OctoDesk, CutPaste Pro, Exif View & Clean,
 * DeskTidy, BulkRename, DropShelf, OctoView) as drafts in every site language without touching existing pages.
 */
return new class extends Migration
{
    public function up(): void
    {
        (new ProgramSeeder)->run();
    }

    public function down(): void
    {
        // Pages may have been edited and published since; manage removal in the admin.
    }
};
